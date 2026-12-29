use super::*;
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};
pub const HOST: &str = "huggingface.co/FluidVoice-Labs";
pub const FORMAT: &str = "ONNX";
pub const SIZE: &str = "801 MB";
pub const FOLDER: &str = "fluid-speech-pro-onnx";
const MODEL: &str = "https://huggingface.co/FluidVoice-Labs/fluid-speech-pro-onnx/resolve/fa588e9f87f1b9ad0ca2e2d8f7eaf84dc3803581";
const FILES: &[(&str, u64, &str)] = &[
    (
        "decoder.int8.onnx",
        4797,
        "0bd3e225124a8a90373e500f62516270fd85fdf42237aa569489b232d21cac08",
    ),
    (
        "decoder.int8.onnx.data",
        47251456,
        "632c3cbf59d3e52d2f7f4dda3bf8e28c045f7a3bb3dbef0f44529ba63926efaa",
    ),
    (
        "encoder-model.int8.onnx",
        955592,
        "07ad77459bd3bb165c2c53e978ed1dfd64c6e129b18af2ec5ee38343be1d4451",
    ),
    (
        "encoder-model.int8.onnx.data",
        745971712,
        "d2f8bfbb1fa399f207cde85aa3fabee0d67f6730cb31cbf31832c10de69f9c3c",
    ),
    (
        "joiner.int8.onnx",
        2754,
        "c0e995b659ed5e15fc0c38408ee56cd9a03e6d3329f304c32b9d5017c8cdd381",
    ),
    (
        "joiner.int8.onnx.data",
        6564352,
        "7473427ab99417fae8cf7025ba11507cb5dcc223194bae2f79064dde0936d0af",
    ),
    (
        "vocab.txt",
        93939,
        "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
    ),
];
pub fn locations() -> Vec<(PathBuf, &'static str)> {
    vec![(path(), "VocalFlow")]
}
pub fn files(_: &Path) -> Result<Vec<(String, u64, String)>> {
    Ok(FILES
        .iter()
        .map(|&(name, size, sha)| (name.to_owned(), size, sha.to_owned()))
        .collect())
}
pub fn validate(dir: &Path, stop: &Stop) -> Result<()> {
    for &(name, size, digest) in FILES {
        verify(
            &mut fs::File::open(dir.join(name))?,
            &mut std::io::sink(),
            size,
            digest,
            stop,
            |_| {},
        )
        .with_context(|| format!("Could not verify {name}"))?;
    }
    Ok(())
}
pub fn download(temp: &Path, stop: &Stop, progress: impl Fn(u8)) -> Result<PathBuf> {
    let folder = temp.join(FOLDER);
    fs::create_dir(&folder)?;
    let mut done = 0;
    let total = FILES.iter().map(|x| x.1).sum::<u64>();
    for &(name, size, digest) in FILES {
        fetch(
            &format!("{MODEL}/{name}"),
            &folder.join(name),
            size,
            digest,
            stop,
            |n| progress(((done + n) * 100 / total) as u8),
        )?;
        done += size;
    }
    Ok(folder)
}
pub struct Network(OfflineRecognizer);
impl Network {
    pub fn new(dir: &Path) -> Result<Self> {
        let mut config = OfflineRecognizerConfig::default();
        let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
        config.model_config.transducer = OfflineTransducerModelConfig {
            encoder: file("encoder-model.int8.onnx"),
            decoder: file("decoder.int8.onnx"),
            joiner: file("joiner.int8.onnx"),
        };
        config.model_config.tokens = file("vocab.txt");
        config.model_config.model_type = Some("nemo_transducer".into());
        config.model_config.num_threads = 4;
        config.decoding_method = Some("greedy_search".into());
        Ok(Self(
            OfflineRecognizer::create(&config)
                .context("Could not start Fluid Speech Pro with ONNX.")?,
        ))
    }
    pub fn recognize(&self, audio: &[f32], stop: &Stop) -> Result<String> {
        let stream = self.0.create_stream();
        stream.accept_waveform(16000, audio);
        self.0.decode(&stream);
        stop.check()?;
        Ok(stream.get_result().context("Missing ONNX output.")?.text)
    }
}
