// FluidVoice Labs, Fluid Speech Pro. Preserve the original Swift app's four
// compiled models, compute units and greedy token-and-duration decoder.
use super::*;
use objc2::{
    AnyThread,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, ProtocolObject},
};
use objc2_core_ml::{
    MLComputeUnits, MLDictionaryFeatureProvider, MLFeatureProvider, MLModel, MLModelConfiguration,
    MLMultiArray, MLMultiArrayDataType as Kind,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};
use std::collections::HashMap;
pub const HOST: &str = "models.fluidvoice.com";
pub const FORMAT: &str = "Core ML";
pub const SIZE: &str = "652 MB";
pub const FOLDER: &str = "fluid-parakeet-pro-coreml";
const MANIFEST: &str = "94651862cdad19f1ba0a2bed8ec205d664fd2ecd5c031098b347fff77fd79f1d";
const URL: &str =
    "https://models.fluidvoice.com/parakeet/fluid-pro/1.0.0/fluid-parakeet-pro-coreml.tar";
pub fn locations() -> Vec<(PathBuf, &'static str)> {
    let data = directories::BaseDirs::new()
        .unwrap()
        .data_local_dir()
        .to_owned();
    vec![
        (path(), "VocalFlow"),
        (
            data.join("VocalFlow/Models").join(FOLDER),
            "VocalFlow (legacy)",
        ),
        (data.join("FluidAudio/Models").join(FOLDER), "Shared"),
    ]
}
pub fn files(dir: &Path) -> Result<Vec<(String, u64, String)>> {
    #[derive(serde::Deserialize)]
    struct Manifest {
        files: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        path: String,
        size: u64,
        sha256: String,
    }
    let bytes = fs::read(dir.join("manifest.json"))?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == MANIFEST,
        "Unexpected Fluid Speech Pro manifest."
    );
    let m: Manifest = serde_json::from_slice(&bytes)?;
    let mut files = vec![("manifest.json".into(), bytes.len() as u64, MANIFEST.into())];
    files.extend(m.files.into_iter().map(|e| (e.path, e.size, e.sha256)));
    Ok(files)
}
pub fn validate(dir: &Path, stop: &Stop) -> Result<()> {
    for (name, size, digest) in files(dir)? {
        verify(
            &mut fs::File::open(dir.join(&name))?,
            &mut std::io::sink(),
            size,
            &digest,
            stop,
            |_| {},
        )
        .with_context(|| format!("Could not verify {name}"))?;
    }
    Ok(())
}
pub fn download(temp: &Path, stop: &Stop, progress: impl Fn(u8)) -> Result<PathBuf> {
    let archive = temp.join("model.tar");
    fetch(
        URL,
        &archive,
        652482560,
        "f7af24d8352757b088dd18d150dfbbd2adf37f1d5013ebb036674f507a794333",
        stop,
        |n| progress((100 * n / 652482560) as u8),
    )?;
    stop.check()?;
    let out = temp.join("unpacked");
    fs::create_dir(&out)?;
    let status = std::process::Command::new("/usr/bin/tar")
        .env_clear()
        .env("COPYFILE_DISABLE", "1")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&out)
        .args(["--no-same-owner", "--no-same-permissions"])
        .status()?;
    ensure!(status.success(), "Cannot unpack Fluid Speech Pro.");
    let nested = out.join(FOLDER);
    Ok(if nested.is_dir() { nested } else { out })
}
type Tensor = Retained<MLMultiArray>;
type Output = Retained<ProtocolObject<dyn MLFeatureProvider>>;
fn run(model: &MLModel, inputs: &[(&str, &Tensor)]) -> Result<Output> {
    let keys: Vec<_> = inputs.iter().map(|i| NSString::from_str(i.0)).collect();
    let names: Vec<&NSString> = keys.iter().map(|x| &**x).collect();
    let values: Vec<&AnyObject> = inputs.iter().map(|i| &**i.1 as &AnyObject).collect();
    let dict = NSDictionary::from_slices(&names, &values);
    // The provider copies the feature dictionary. The tensors are retained
    // through the synchronous prediction.
    unsafe {
        let input = MLDictionaryFeatureProvider::initWithDictionary_error(
            MLDictionaryFeatureProvider::alloc(),
            &dict,
        )
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        model
            .predictionFromFeatures_error(ProtocolObject::from_ref(&*input))
            .map_err(|e| anyhow::anyhow!("{e}"))
    }
}
fn array(out: &Output, name: &str) -> Result<Tensor> {
    unsafe {
        out.featureValueForName(&NSString::from_str(name))
            .and_then(|v| v.multiArrayValue())
            .with_context(|| format!("Missing Core ML output {name}"))
    }
}
fn scalar(out: &Output, name: &str) -> Result<i32> {
    let a = array(out, name)?;
    ensure!(unsafe { a.count() } > 0, "Missing scalar");
    Ok(unsafe { a.objectAtIndexedSubscript(0) }.as_i32())
}
fn tensor(shape: &[usize], kind: Kind) -> Result<Tensor> {
    let dims = NSArray::from_retained_slice(
        &shape
            .iter()
            .copied()
            .map(NSNumber::new_usize)
            .collect::<Vec<_>>(),
    );
    unsafe {
        MLMultiArray::initWithShape_dataType_error(MLMultiArray::alloc(), &dims, kind)
            .map_err(|e| anyhow::anyhow!("{e}"))
    }
}
#[allow(deprecated)]
fn floats(shape: &[usize], data: &[f32]) -> Result<Tensor> {
    let a = tensor(shape, Kind::Float32)?;
    // New arrays are dense, zero-padded to the fixed model shape.
    unsafe {
        let count = a.count() as usize;
        ensure!(data.len() <= count, "Audio exceeds model window");
        let ptr = a.dataPointer().cast::<f32>().as_ptr();
        ptr.copy_from_nonoverlapping(data.as_ptr(), data.len());
        ptr.add(data.len()).write_bytes(0, count - data.len());
    }
    Ok(a)
}
#[allow(deprecated)]
fn integer(shape: &[usize], value: i32) -> Result<Tensor> {
    let a = tensor(shape, Kind::Int32)?;
    unsafe { a.dataPointer().cast::<i32>().as_ptr().write(value) }
    Ok(a)
}

pub struct Network {
    pre: Retained<MLModel>,
    encoder: Retained<MLModel>,
    decoder: Retained<MLModel>,
    joint: Retained<MLModel>,
    vocab: HashMap<String, String>,
}
// MLModel has no main-thread affinity. Engine's mutex serializes all use,
// including preview and final inference. No intermediate tensors escape.
unsafe impl Send for Network {}
impl Network {
    pub fn new(dir: &Path) -> Result<Self> {
        autoreleasepool(|_| {
            let load = |name: &str, units: MLComputeUnits| -> Result<Retained<MLModel>> {
                let path = dir.join(format!("{name}.mlmodelc"));
                let url = NSURL::fileURLWithPath_isDirectory(
                    &NSString::from_str(path.to_str().context("Invalid model path")?),
                    true,
                );
                unsafe {
                    let config = MLModelConfiguration::new();
                    config.setComputeUnits(units);
                    MLModel::modelWithContentsOfURL_configuration_error(&url, &config)
                        .map_err(|err| anyhow::anyhow!("{name}: {err}"))
                }
            };
            Ok(Self {
                pre: load("Preprocessor", MLComputeUnits::CPUOnly)?,
                encoder: load("Encoder", MLComputeUnits::CPUAndNeuralEngine)?,
                decoder: load("Decoder", MLComputeUnits::CPUOnly)?,
                joint: load("JointDecision", MLComputeUnits::CPUOnly)?,
                vocab: serde_json::from_slice(&fs::read(dir.join("parakeet_vocab.json"))?)?,
            })
        })
    }
    fn predict(&self, token: i32, state: Option<&Output>) -> Result<Output> {
        let previous = |key: &str| match state {
            Some(s) => array(s, key),
            None => floats(&[2, 1, 640], &[]),
        };
        run(
            &self.decoder,
            &[
                ("targets", &integer(&[1, 1], token)?),
                ("target_length", &integer(&[1], 1)?),
                ("h_in", &previous("h_out")?),
                ("c_in", &previous("c_out")?),
            ],
        )
    }
    pub fn recognize(&self, audio: &[f32], stop: &Stop) -> Result<String> {
        autoreleasepool(|_| self.decode(audio, stop))
    }
    #[allow(deprecated)]
    fn decode(&self, audio: &[f32], stop: &Stop) -> Result<String> {
        let features = run(
            &self.pre,
            &[
                ("audio_signal", &floats(&[1, 240000], audio)?),
                ("audio_length", &integer(&[1], audio.len() as i32)?),
            ],
        )?;
        let encoded = run(
            &self.encoder,
            &[
                ("mel", &array(&features, "mel")?),
                ("mel_length", &array(&features, "mel_length")?),
            ],
        )?;
        let frames = array(&encoded, "encoder")?;
        let length = scalar(&encoded, "encoder_length")?.clamp(0, 188) as usize;
        let step = floats(&[1, 1024, 1], &[])?;
        // The pinned encoder returns Float32 [1, 1024, 188]. Respect padding
        // in the underlying storage instead of assuming a fixed frame stride.
        let (source, dest, stride, time_stride) = unsafe {
            let shape = frames.shape();
            ensure!(
                frames.dataType() == Kind::Float32
                    && shape.count() == 3
                    && shape.objectAtIndex(1).as_usize() == 1024
                    && shape.objectAtIndex(2).as_usize() >= length,
                "Unexpected encoder output"
            );
            let strides = frames.strides();
            (
                frames.dataPointer().cast::<f32>().as_ptr(),
                step.dataPointer().cast::<f32>().as_ptr(),
                strides.objectAtIndex(1).as_usize(),
                strides.objectAtIndex(2).as_usize(),
            )
        };
        const BLANK: i32 = 8192;
        let mut state = self.predict(BLANK, None)?;
        let (mut frame, mut repeats, mut text) = (0, 0, String::new());
        while frame < length {
            stop.check()?;
            for i in 0..1024 {
                unsafe { *dest.add(i) = *source.add(i * stride + frame * time_stride) }
            }
            let decision = run(
                &self.joint,
                &[
                    ("encoder_step", &step),
                    ("decoder_step", &array(&state, "decoder")?),
                ],
            )?;
            let id = scalar(&decision, "token_id")?;
            let duration = scalar(&decision, "duration")?;
            if id != BLANK {
                let token = self
                    .vocab
                    .get(&id.to_string())
                    .context("Unknown speech token")?;
                if !token.starts_with("<|") && token != "<unk>" {
                    text.push_str(token)
                }
                state = self.predict(id, Some(&state))?;
            }
            if duration > 0 || id == BLANK || repeats >= 9 {
                frame += duration.max(1) as usize;
                repeats = 0
            } else {
                repeats += 1
            }
        }
        Ok(text)
    }
}
