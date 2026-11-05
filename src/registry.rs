use std::any::TypeId;

use crate::{Error, Model, ModelInfo, Result};

#[derive(Clone, Copy, Debug)]
pub struct RegisteredModel {
    pub type_id: TypeId,
    pub info: &'static ModelInfo,
}

#[derive(Clone, Debug, Default)]
pub struct ModelRegistry {
    models: Vec<RegisteredModel>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<M: Model>(mut self) -> Self {
        if !self
            .models
            .iter()
            .any(|model| model.type_id == TypeId::of::<M>())
        {
            self.models.push(RegisteredModel {
                type_id: TypeId::of::<M>(),
                info: &M::INFO,
            });
        }
        self
    }

    pub fn models(&self) -> &[RegisteredModel] {
        &self.models
    }

    pub fn contains<M: Model>(&self) -> bool {
        self.models
            .iter()
            .any(|model| model.type_id == TypeId::of::<M>())
    }

    pub(crate) fn require<M: Model>(&self) -> Result<()> {
        if self.contains::<M>() {
            Ok(())
        } else {
            Err(Error::ModelNotRegistered(M::INFO.rust_name))
        }
    }
}
