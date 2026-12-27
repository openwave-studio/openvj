//! Plays clip sound through an audio output device.

use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::mixer::{Mixer, Voice};

/// Names of the available output devices, default first.
pub fn output_device_names() -> Vec<String> {
    let host = cpal::default_host();
    let default = host.default_output_device().and_then(|d| d.description().ok()).map(|d| d.name().to_owned());
    let mut names: Vec<String> = host
        .output_devices()
        .map(|devs| devs.filter_map(|d| d.description().ok().map(|d| d.name().to_owned())).collect())
        .unwrap_or_default();
    if let Some(default) = default {
        names.retain(|n| *n != default);
        names.insert(0, default);
    }
    names
}

/// What the frame loop hands the audio thread.
#[derive(Default)]
struct Shared {
    /// The newest list of voices, taken by the audio thread.
    voices: Option<Vec<Voice>>,
    /// Linear master gain.
    master: f32,
}

/// A running output stream. Dropping it stops the sound.
pub struct AudioOutput {
    _stream: cpal::Stream,
    shared: Arc<Mutex<Shared>>,
    sample_rate: u32,
    name: String,
}

impl AudioOutput {
    /// Opens the named output device, or the default one.
    pub fn open(name: Option<&str>) -> Result<Self> {
        let host = cpal::default_host();
        let device = match name {
            Some(name) => host
                .output_devices()?
                .find(|d| d.description().is_ok_and(|desc| desc.name() == name))
                .ok_or_else(|| anyhow!("no output device called {name}"))?,
            None => host.default_output_device().context("no audio output device")?,
        };
        let name = device.description().map(|d| d.name().to_owned()).unwrap_or_else(|_| "output".into());
        let config = device.default_output_config().context("output device has no usable config")?;
        let sample_rate = config.sample_rate();
        let channels = config.channels().max(1) as usize;
        let shared = Arc::new(Mutex::new(Shared { voices: None, master: 1.0 }));
        let mixer = Mixer::new(sample_rate);
        let s = shared.clone();
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.into(), channels, mixer, s),
            SampleFormat::I16 => build::<i16>(&device, config.into(), channels, mixer, s),
            SampleFormat::I32 => build::<i32>(&device, config.into(), channels, mixer, s),
            SampleFormat::U16 => build::<u16>(&device, config.into(), channels, mixer, s),
            other => bail!("unsupported sample format {other}"),
        }
        .with_context(|| format!("could not open {name}"))?;
        stream.play().with_context(|| format!("could not start {name}"))?;
        Ok(Self { _stream: stream, shared, sample_rate, name })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The device's sample rate: sounds decoded at this rate play without resampling.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Sets what should sound now; call once per frame. `master` is a linear gain.
    pub fn set_voices(&self, voices: Vec<Voice>, master: f32) {
        if let Ok(mut s) = self.shared.lock() {
            s.voices = Some(voices);
            s.master = master;
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    mut mixer: Mixer,
    shared: Arc<Mutex<Shared>>,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let mut stereo: Vec<f32> = Vec::with_capacity(8192);
    let mut master = 1.0f32;
    let stream = device.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _: &_| {
            // Never block the audio thread: if the frame loop holds the lock, keep the last voices.
            if let Ok(mut s) = shared.try_lock() {
                if let Some(voices) = s.voices.take() {
                    mixer.update(&voices);
                }
                master = s.master;
            }
            let frames = data.len() / channels;
            stereo.clear();
            stereo.resize(frames * 2, 0.0);
            mixer.render(&mut stereo, std::time::Instant::now());
            for (out, lr) in data.chunks_mut(channels).zip(stereo.chunks(2)) {
                let (l, r) = ((lr[0] * master).clamp(-1.0, 1.0), (lr[1] * master).clamp(-1.0, 1.0));
                match out.len() {
                    1 => out[0] = T::from_sample_((l + r) * 0.5),
                    _ => {
                        out[0] = T::from_sample_(l);
                        out[1] = T::from_sample_(r);
                        for o in &mut out[2..] {
                            *o = T::from_sample_(0.0);
                        }
                    }
                }
            }
        },
        |e| eprintln!("openVJ: audio output error: {e}"),
        None,
    )?;
    Ok(stream)
}
