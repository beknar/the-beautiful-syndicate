use std::marker::PhantomData;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::prelude::*;
use serde::de::DeserializeOwned;

#[derive(Default, TypePath)]
pub struct RonLoader<T> {
    _marker: PhantomData<fn() -> T>,
}

#[derive(Debug)]
pub struct RonLoadError(String);

impl std::fmt::Display for RonLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for RonLoadError {}

impl<T> AssetLoader for RonLoader<T>
where
    T: Asset + DeserializeOwned + TypePath,
{
    type Asset = T;
    type Settings = ();
    type Error = RonLoadError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<T, Self::Error> {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .await
            .map_err(|err| RonLoadError(err.to_string()))?;
        let text = std::str::from_utf8(&bytes).map_err(|err| RonLoadError(err.to_string()))?;
        ron::from_str(text).map_err(|err| RonLoadError(err.to_string()))
    }

    fn extensions(&self) -> &[&str] {
        &["ron"]
    }
}

pub fn parse_ron<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    ron::from_str(text).map_err(|err| err.to_string())
}
