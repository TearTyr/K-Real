use crate::fasthash::FastMap;
use crate::intern::SymId;

pub const MAX_SHAPE_FIELDS: usize = 16;
const MAX_SHAPES: usize = 65_535;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(pub u32);

#[derive(Debug, Clone)]
pub struct Shape {
    pub keys: Vec<SymId>,
    pub index: FastMap<SymId, u16>,
    pub transitions: FastMap<SymId, ShapeId>,
}

/// Hidden-class transition tree (V8 / QuickJS style) for compact dynamic maps.
pub struct ShapeTable {
    shapes: Vec<Shape>,
}

impl Default for ShapeTable {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapeTable {
    pub fn new() -> Self {
        Self {
            shapes: vec![Shape {
                keys: Vec::new(),
                index: FastMap::default(),
                transitions: FastMap::default(),
            }],
        }
    }

    pub fn field_offset(&self, shape: ShapeId, key: SymId) -> Option<u16> {
        self.shapes
            .get(shape.0 as usize)
            .and_then(|s| s.index.get(&key).copied())
    }

    pub fn keys_of(&self, shape: ShapeId) -> &[SymId] {
        self.shapes
            .get(shape.0 as usize)
            .map_or(&[], |s| s.keys.as_slice())
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn transition(&mut self, from: ShapeId, key: SymId) -> Option<ShapeId> {
        let cur = self.shapes.get(from.0 as usize)?;
        if let Some(&next) = cur.transitions.get(&key) {
            return Some(next);
        }
        if cur.keys.len() >= MAX_SHAPE_FIELDS || self.shapes.len() >= MAX_SHAPES {
            return None;
        }
        let mut keys = cur.keys.clone();
        let mut index = cur.index.clone();
        let offset = keys.len() as u16;
        keys.push(key);
        index.insert(key, offset);
        let new_id = ShapeId(self.shapes.len() as u32);
        self.shapes.push(Shape {
            keys,
            index,
            transitions: FastMap::default(),
        });
        if let Some(parent) = self.shapes.get_mut(from.0 as usize) {
            parent.transitions.insert(key, new_id);
        }
        Some(new_id)
    }
}
