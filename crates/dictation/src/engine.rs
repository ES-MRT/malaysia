#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals
)]
mod sherpa {
    include!(concat!(env!("OUT_DIR"), "/sherpa.rs"));
}

use std::error::Error;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use config::DICTATION_MODEL_FILES;
use sherpa::*;

const THREADS: i32 = 2;

pub struct Engine {
    recognizer: *const SherpaOnnxOnlineRecognizer,
    stream: *const SherpaOnnxOnlineStream,
    rate: i32,
}

impl Engine {
    pub fn load(model: &Path, language: &str, rate: usize) -> Result<Engine, Box<dyn Error>> {
        let mut files = Vec::new();
        for file in DICTATION_MODEL_FILES {
            files.push(CString::new(model.join(file).as_os_str().as_bytes())?);
        }
        let language = CString::new(language)?;
        let mut config: SherpaOnnxOnlineRecognizerConfig = unsafe { std::mem::zeroed() };
        config.model_config.transducer.encoder = files[0].as_ptr();
        config.model_config.transducer.decoder = files[1].as_ptr();
        config.model_config.transducer.joiner = files[2].as_ptr();
        config.model_config.tokens = files[3].as_ptr();
        config.model_config.num_threads = THREADS;
        let recognizer = unsafe { SherpaOnnxCreateOnlineRecognizer(&config) };
        if recognizer.is_null() {
            return Err("the model was not loaded".into());
        }
        let stream = unsafe { SherpaOnnxCreateOnlineStream(recognizer) };
        unsafe { SherpaOnnxOnlineStreamSetOption(stream, c"language".as_ptr(), language.as_ptr()) };
        Ok(Engine {
            recognizer,
            stream,
            rate: rate as i32,
        })
    }

    pub fn hear(&self, samples: &[f32]) -> String {
        let count = samples.len() as i32;
        unsafe {
            SherpaOnnxOnlineStreamAcceptWaveform(self.stream, self.rate, samples.as_ptr(), count)
        };
        self.text()
    }

    pub fn finish(&self) -> String {
        unsafe { SherpaOnnxOnlineStreamInputFinished(self.stream) };
        self.text()
    }

    fn text(&self) -> String {
        unsafe {
            while SherpaOnnxIsOnlineStreamReady(self.recognizer, self.stream) == 1 {
                SherpaOnnxDecodeOnlineStream(self.recognizer, self.stream);
            }
            let result = SherpaOnnxGetOnlineStreamResult(self.recognizer, self.stream);
            let Some(heard) = result.as_ref().filter(|heard| !heard.text.is_null()) else {
                return String::new();
            };
            let text = CStr::from_ptr(heard.text).to_string_lossy().into_owned();
            SherpaOnnxDestroyOnlineRecognizerResult(result);
            text
        }
    }
}
