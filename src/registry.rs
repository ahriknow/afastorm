use std::any::TypeId;

use crate::{Error, IndexDefinition, ModelInfo, ModelMetadata, Result};

#[derive(Clone, Copy, Debug)]
pub struct RegisteredModel {
    pub type_id: TypeId,
    pub info: &'static ModelInfo,
}

#[derive(Clone, Debug, Default)]
pub struct ModelRegistry {
    models: Vec<RegisteredModel>,
    indexes: Vec<IndexDefinition>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<M: ModelMetadata>(mut self) -> Self {
        if !self
            .models
            .iter()
            .any(|model| model.type_id == TypeId::of::<M>())
        {
            self.models.push(RegisteredModel {
                type_id: TypeId::of::<M>(),
                info: &M::INFO,
            });
            for index in M::INDEXES {
                let mut definition = IndexDefinition::new(index.name, M::INFO.table_name);
                for column in index.columns {
                    definition = definition.column(*column);
                }
                if index.unique {
                    definition = definition.unique();
                }
                self.indexes.push(definition);
            }
        }
        self
    }

    pub fn models(&self) -> &[RegisteredModel] {
        &self.models
    }

    pub fn merge(mut self, other: Self) -> Self {
        for model in other.models {
            if !self
                .models
                .iter()
                .any(|registered| registered.type_id == model.type_id)
            {
                self.models.push(model);
            }
        }
        self.indexes.extend(other.indexes);
        self
    }

    pub fn index(mut self, index: IndexDefinition) -> Self {
        self.indexes.push(index);
        self
    }

    pub fn indexes(&self) -> &[IndexDefinition] {
        &self.indexes
    }

    pub fn contains<M: ModelMetadata>(&self) -> bool {
        self.models
            .iter()
            .any(|model| model.type_id == TypeId::of::<M>())
    }

    pub(crate) fn require<M: ModelMetadata>(&self) -> Result<()> {
        if self.contains::<M>() {
            Ok(())
        } else {
            Err(Error::ModelNotRegistered(M::INFO.rust_name))
        }
    }
}
