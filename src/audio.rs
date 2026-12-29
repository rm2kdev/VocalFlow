use anyhow::{Context, Result, bail};
use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{Arc, Mutex};

pub const RATE: usize = 16000;
pub const LIMIT: usize = RATE * 1800;
#[derive(Default)]
pub struct Buffer {
    pub samples: Vec<f32>,
    pub error: Option<String>,
}
impl Buffer {
    pub fn levels(&self) -> Vec<f32> {
        let n = self.samples.len();
        (0..26)
            .rev()
            .map(|i| {
                let Some(end) = (n / 512 * 512).checked_sub((i + 1) * 512) else {
                    return 0.;
                };
                let end = end + 512;
                let rms = (self
                    .samples
                    .get(end - 512..end)
                    .unwrap_or_default()
                    .iter()
                    .map(|v| v * v)
                    .sum::<f32>()
                    / 512.)
                    .sqrt();
                ((20. * rms.max(0.00001).log10() + 58.) / 52.).clamp(0., 1.)
            })
            .collect()
    }
}

// Weighted downmix and box filter. Carry the fractional frame across callbacks.
#[derive(Default)]
struct Converter {
    weight: usize,
    sum: f32,
}
impl Converter {
    fn push(&mut self, output: &mut Vec<f32>, mut frame: usize, sample: f32, rate: usize) {
        while frame > 0 && output.len() < LIMIT {
            let n = frame.min(rate - self.weight);
            self.sum += sample * n as f32;
            self.weight += n;
            frame -= n;
            if self.weight == rate {
                output.push(self.sum / rate as f32);
                self.weight = 0;
                self.sum = 0.;
            }
        }
    }
}
fn stream<T: SizedSample>(
    dev: &Device,
    config: &StreamConfig,
    buf: Arc<Mutex<Buffer>>,
) -> Result<Stream>
where
    f32: FromSample<T>,
{
    let error = buf.clone();
    let mut converter = Converter::default();
    let channels = config.channels as usize;
    let rate = config.sample_rate.0 as usize;
    Ok(dev.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut buffer = buf.lock().unwrap();
            for frame in data.chunks_exact(channels) {
                let sample =
                    frame.iter().map(|&s| f32::from_sample_(s)).sum::<f32>() / channels as f32;
                converter.push(&mut buffer.samples, RATE, sample, rate);
            }
        },
        move |e| error.lock().unwrap().error = Some(e.to_string()),
        None,
    )?)
}
pub struct Mic {
    pub buffer: Arc<Mutex<Buffer>>,
    _stream: Stream,
}
impl Mic {
    pub fn start() -> Result<Self> {
        let dev = cpal::default_host()
            .default_input_device()
            .context("No input device. Check your microphone.")?;
        let cfg = dev.default_input_config()?;
        let buffer = Arc::new(Mutex::new(Buffer::default()));
        macro_rules! input {
            ($t:ty) => {
                stream::<$t>(&dev, &cfg.config(), buffer.clone())?
            };
        }
        let s = match cfg.sample_format() {
            SampleFormat::F32 => input!(f32),
            SampleFormat::F64 => input!(f64),
            SampleFormat::I16 => input!(i16),
            SampleFormat::U16 => input!(u16),
            SampleFormat::I32 => input!(i32),
            SampleFormat::U32 => input!(u32),
            SampleFormat::I8 => input!(i8),
            SampleFormat::U8 => input!(u8),
            _ => bail!("Unsupported microphone format."),
        };
        s.play()?;
        Ok(Self { buffer, _stream: s })
    }
    pub fn finish(self) -> Vec<f32> {
        drop(self._stream);
        std::mem::take(&mut self.buffer.lock().unwrap().samples)
    }
}
#[test]
fn resampling() {
    for rate in [8000, 44100, 48000, 96000] {
        let mut c = Converter::default();
        let mut out = vec![];
        for _ in 0..rate {
            c.push(&mut out, RATE, 0.25, rate)
        }
        assert_eq!(out, vec![0.25; RATE])
    }
}
