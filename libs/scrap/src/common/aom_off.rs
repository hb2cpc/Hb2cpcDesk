// Stand-in for `aom.rs` when libaom is left out of the binary. Constructors fail and
// `disable_av1()` reports no AV1 ability, so peers negotiate VP9/VP8/H26x instead.

use crate::{
    codec::{EncoderApi, EncoderCfg},
    common::GoogleImage,
    EncodeFrame, EncodeInput, EncodeYuvFormat, Error, Result,
};
use base::message_proto::{Chroma, VideoFrame};
use hbb_common::{bail, ResultType};

#[derive(Clone, Copy, Debug)]
pub struct AomEncoderConfig {
    pub width: u32,
    pub height: u32,
    pub quality: f32,
    pub keyframe_interval: Option<usize>,
}

pub enum AomEncoder {}

impl EncoderApi for AomEncoder {
    fn new(_cfg: EncoderCfg, _i444: bool) -> ResultType<Self> {
        bail!("AV1 is not included in this build")
    }

    fn encode_to_message(&mut self, _input: EncodeInput, _ms: i64) -> ResultType<VideoFrame> {
        match *self {}
    }

    fn yuvfmt(&self) -> EncodeYuvFormat {
        match *self {}
    }

    #[cfg(feature = "vram")]
    fn input_texture(&self) -> bool {
        match *self {}
    }

    fn set_quality(&mut self, _ratio: f32) -> ResultType<()> {
        match *self {}
    }

    fn bitrate(&self) -> u32 {
        match *self {}
    }

    fn support_changing_quality(&self) -> bool {
        match *self {}
    }

    fn latency_free(&self) -> bool {
        match *self {}
    }

    fn is_hardware(&self) -> bool {
        match *self {}
    }

    fn disable(&self) {
        match *self {}
    }
}

impl AomEncoder {
    pub fn encode(
        &mut self,
        _ms: i64,
        _data: &[u8],
        _stride_align: usize,
    ) -> Result<std::iter::Empty<EncodeFrame<'_>>> {
        match *self {}
    }
}

pub enum AomDecoder {}

impl AomDecoder {
    pub fn new() -> Result<Self> {
        Err(Error::FailedCall("AV1 is not included in this build".to_owned()))
    }

    pub fn decode(&mut self, _data: &[u8]) -> Result<std::iter::Empty<Image>> {
        match *self {}
    }

    pub fn flush(&mut self) -> Result<std::iter::Empty<Image>> {
        match *self {}
    }
}

pub struct Image;

impl Image {
    pub fn new() -> Self {
        Image
    }

    pub fn is_null(&self) -> bool {
        true
    }
}

impl GoogleImage for Image {
    fn width(&self) -> usize {
        0
    }

    fn height(&self) -> usize {
        0
    }

    fn stride(&self) -> Vec<i32> {
        Vec::new()
    }

    fn planes(&self) -> Vec<*mut u8> {
        Vec::new()
    }

    fn chroma(&self) -> Chroma {
        Chroma::I420
    }
}
