//! System-audio capture via the macOS CoreAudio **process tap** (macOS 14.4+).
//!
//! Adapted closely from anarlog's `audio-actual/src/speaker/macos.rs`, stripped
//! down to: create a global tap -> aggregate device -> IO proc that pushes f32
//! samples into a ring buffer the main thread drains. This is the one thing a
//! browser plugin cannot do; it captures EVERYTHING playing (Teams, Zoom, etc.)
//! regardless of which app or output device, no BlackHole needed.

use anyhow::Result;
use ringbuf::traits::{Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use ca::aggregate_device_keys as agg_keys;
use cidre::{arc, av, cat, cf, core_audio as ca, ns, os};

pub const TAP_DEVICE_NAME: &str = "echo-capture-tap";
const RING_CAPACITY: usize = 48_000 * 16; // ~16s of mono f32 headroom

/// Audio-callback context: the IO proc writes converted f32 samples here.
pub struct Ctx {
    producer: HeapProd<f32>,
    common_format: av::audio::CommonFormat,
}

/// A running tap. Keep it alive while recording; dropping it stops capture.
pub struct SystemCapture {
    _device: ca::hardware::StartedDevice<ca::AggregateDevice>,
    _ctx: Box<Ctx>,
    _tap: ca::TapGuard,
    pub sample_rate: u32,
}

pub struct SystemTap {
    tap: ca::TapGuard,
    agg_desc: arc::Retained<cf::DictionaryOf<cf::String, cf::Type>>,
}

impl SystemTap {
    pub fn new() -> Result<Self> {
        let tap_desc = ca::TapDesc::with_mono_global_tap_excluding_processes(&ns::Array::new());
        let tap = tap_desc.create_process_tap()?;

        let sub_tap = cf::DictionaryOf::with_keys_values(
            &[ca::sub_device_keys::uid()],
            &[tap.uid().unwrap().as_type_ref()],
        );

        let agg_desc = cf::DictionaryOf::with_keys_values(
            &[
                agg_keys::is_private(),
                agg_keys::tap_auto_start(),
                agg_keys::name(),
                agg_keys::uid(),
                agg_keys::tap_list(),
            ],
            &[
                cf::Boolean::value_true().as_type_ref(),
                cf::Boolean::value_false(),
                cf::String::from_str(TAP_DEVICE_NAME).as_ref(),
                &cf::Uuid::new().to_cf_string(),
                &cf::ArrayOf::from_slice(&[sub_tap.as_ref()]),
            ],
        );

        Ok(Self { tap, agg_desc })
    }

    pub fn sample_rate(&self) -> u32 {
        self.tap.asbd().unwrap().sample_rate as u32
    }

    fn start_device(
        &self,
        ctx: &mut Box<Ctx>,
    ) -> Result<ca::hardware::StartedDevice<ca::AggregateDevice>> {
        let agg_device = ca::AggregateDevice::with_desc(&self.agg_desc)?;
        let proc_id = agg_device.create_io_proc_id(proc, Some(ctx))?;
        let started = ca::device_start(agg_device, Some(proc_id))?;
        Ok(started)
    }

    /// Begin capturing. Returns the running capture handle + a consumer of
    /// interleaved-mono f32 samples.
    pub fn start(self) -> Result<(SystemCapture, HeapCons<f32>)> {
        let asbd = self.tap.asbd().unwrap();
        let sample_rate = asbd.sample_rate as u32;
        let format = av::AudioFormat::with_asbd(&asbd).unwrap();
        let common_format = format.common_format();

        let rb = HeapRb::<f32>::new(RING_CAPACITY);
        let (producer, consumer) = rb.split();

        let mut ctx = Box::new(Ctx { producer, common_format });
        let device = self.start_device(&mut ctx)?;

        Ok((
            SystemCapture {
                _device: device,
                _ctx: ctx,
                _tap: self.tap,
                sample_rate,
            },
            consumer,
        ))
    }
}

extern "C" fn proc(
    _device: ca::Device,
    _now: &cat::AudioTimeStamp,
    input_data: &cat::AudioBufList<1>,
    _input_time: &cat::AudioTimeStamp,
    _output_data: &mut cat::AudioBufList<1>,
    _output_time: &cat::AudioTimeStamp,
    ctx: Option<&mut Ctx>,
) -> os::Status {
    let ctx = ctx.unwrap();
    let buf = &input_data.buffers[0];
    if buf.data_bytes_size == 0 || buf.data.is_null() {
        return os::Status::NO_ERR;
    }
    match ctx.common_format {
        av::audio::CommonFormat::PcmF32 => push::<f32>(ctx, buf, |s| s),
        av::audio::CommonFormat::PcmF64 => push::<f64>(ctx, buf, |s| s as f32),
        av::audio::CommonFormat::PcmI32 => push::<i32>(ctx, buf, |s| s as f32 / i32::MAX as f32),
        av::audio::CommonFormat::PcmI16 => push::<i16>(ctx, buf, |s| s as f32 / i16::MAX as f32),
        _ => {}
    }
    os::Status::NO_ERR
}

fn read_samples<T: Copy>(buffer: &cat::AudioBuf) -> Option<&[T]> {
    let byte_count = buffer.data_bytes_size as usize;
    if byte_count == 0 || buffer.data.is_null() {
        return None;
    }
    let data = buffer.data as *const T;
    if (data as usize) % std::mem::align_of::<T>() != 0 {
        return None;
    }
    let n = byte_count / std::mem::size_of::<T>();
    (n > 0).then(|| unsafe { std::slice::from_raw_parts(data, n) })
}

fn push<T: Copy + 'static>(ctx: &mut Ctx, buffer: &cat::AudioBuf, convert: impl Fn(T) -> f32) {
    let Some(samples) = read_samples::<T>(buffer) else {
        return;
    };
    let mut scratch = [0.0f32; 4096];
    for chunk in samples.chunks(scratch.len()) {
        for (i, &s) in chunk.iter().enumerate() {
            scratch[i] = convert(s);
        }
        let _ = ctx.producer.push_slice(&scratch[..chunk.len()]);
    }
}
