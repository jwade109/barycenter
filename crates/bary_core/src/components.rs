use crate::{
    entity::Ent,
    result::{BaryError, BaryResult},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EntitySpawner {
    next_id: Ent,
}

impl Default for EntitySpawner {
    fn default() -> Self {
        Self { next_id: Ent(0) }
    }
}

impl EntitySpawner {
    pub fn get_and_increment(&mut self) -> Ent {
        let ret = self.next_id;
        self.next_id.0 += 1;
        ret
    }

    pub fn next(&self) -> Ent {
        self.next_id
    }

    pub fn set_next(&mut self, e: Ent) {
        self.next_id = e;
    }
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Components<E> {
    values: BTreeMap<Ent, E>,
    id: EntitySpawner,
}

impl<E> Default for Components<E> {
    fn default() -> Self {
        Self {
            values: BTreeMap::default(),
            id: EntitySpawner::default(),
        }
    }
}

impl<E> Components<E> {
    #[deprecated]
    pub fn spawn(&mut self, id: Ent, e: E) {
        self.values.insert(id, e);
    }

    pub fn spawn_new(&mut self, e: E) -> Ent {
        let id = self.id.get_and_increment();
        self.values.insert(id, e);
        id
    }

    pub fn update(&mut self, id: Ent, e: E) {
        debug_assert!(self.values.contains_key(&id));

        self.values.insert(id, e);
    }

    pub fn despawn(&mut self, id: Ent) -> BaryResult<E> {
        debug_assert!(self.has_entity(id));

        let e = self.values.remove(&id);
        if let Some(e) = e {
            Ok(e)
        } else {
            Err(BaryError::EntityNotFound(id))
        }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn has_entity(&self, id: Ent) -> bool {
        self.values.contains_key(&id)
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }

    pub fn ids(&self) -> impl Iterator<Item = Ent> {
        self.values.keys().copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Ent, &E)> {
        self.values.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Ent, &mut E)> {
        self.values.iter_mut()
    }

    pub fn values(&self) -> impl Iterator<Item = &E> {
        self.values.values()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut E> {
        self.values.values_mut()
    }

    pub fn get(&self, id: Ent) -> Option<&E> {
        self.values.get(&id)
    }

    pub fn expect(&self, id: Ent, desc: &str) -> &E {
        if let Some(val) = self.get(id) {
            return val;
        } else {
            panic!("Failed to get ID {id}: {desc}");
        }
    }

    pub fn expect_mut(&mut self, id: Ent, desc: &str) -> &mut E {
        if let Ok(val) = self.try_get_mut(id) {
            return val;
        } else {
            panic!("Failed to get ID {id}: {desc}");
        }
    }

    pub fn require(&self, id: Ent) -> &E {
        self.values.get(&id).unwrap()
    }

    pub fn require_mut(&mut self, id: Ent) -> &E {
        self.values.get_mut(&id).unwrap()
    }

    pub fn try_get(&self, id: Ent) -> BaryResult<&E> {
        self.values.get(&id).ok_or(BaryError::EntityNotFound(id))
    }

    pub fn try_get_mut(&mut self, id: Ent) -> BaryResult<&mut E> {
        self.values
            .get_mut(&id)
            .ok_or(BaryError::EntityNotFound(id))
    }

    pub fn retain<F>(&mut self, func: F)
    where
        F: FnMut(&Ent, &mut E) -> bool,
    {
        self.values.retain(func);
    }
}

impl<E> std::fmt::Debug for Components<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} components", self.values.len(),)
    }
}
