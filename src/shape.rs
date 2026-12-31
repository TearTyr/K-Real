use crate::intern::{IdTable, NO_ID, SymId, hash_id};

pub const MAX_SHAPE_FIELDS: usize = 16;
const MAX_SHAPES: usize = 65_535;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeId(pub u32);

#[derive(Debug, Clone)]
struct Shape {
    keys: Vec<SymId>,
    parent: ShapeId,
    /// The transition taken last. Records of one kind repeat it every time.
    recent: (SymId, ShapeId),
}

/// Hidden-class transition tree (V8 / QuickJS style) for compact dynamic maps.
pub struct ShapeTable {
    shapes: Vec<Shape>,
    /// Finds a child shape by its parent and last key.
    children: IdTable,
}

impl Default for ShapeTable {
    fn default() -> Self {
        Self::new()
    }
}

/// No symbol has this id, so an unused `recent` entry never matches.
const NO_KEY: (SymId, ShapeId) = (SymId(u32::MAX), ShapeId(0));

impl ShapeTable {
    pub fn new() -> Self {
        Self {
            shapes: vec![Shape {
                keys: Vec::new(),
                parent: ShapeId(0),
                recent: NO_KEY,
            }],
            children: IdTable::default(),
        }
    }

    #[inline]
    pub fn field_offset(&self, shape: ShapeId, key: SymId) -> Option<u16> {
        let at = self.keys_of(shape).iter().position(|&k| k == key)?;
        Some(at as u16)
    }

    #[inline]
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
        if cur.recent.0 == key {
            return Some(cur.recent.1);
        }
        let hash = hash_id(from.0.rotate_left(16) ^ key.0);
        let (slot, found) = self.children.probe(hash, |id| {
            let child = self.shapes.get(id as usize)?;
            Some(child.parent == from && child.keys.last() == Some(&key))
        });
        let next = if found != NO_ID {
            ShapeId(found)
        } else {
            if cur.keys.len() >= MAX_SHAPE_FIELDS || self.shapes.len() >= MAX_SHAPES {
                return None;
            }
            let mut keys = Vec::with_capacity(cur.keys.len() + 1);
            keys.extend_from_slice(&cur.keys);
            keys.push(key);
            let id = self.shapes.len() as u32;
            self.shapes.push(Shape {
                keys,
                parent: from,
                recent: NO_KEY,
            });
            if !self.children.fill(slot, id) {
                self.children.reset(self.shapes.len());
                for (id, child) in self.shapes.iter().enumerate().skip(1) {
                    let last = child.keys.last().map_or(0, |k| k.0);
                    let hash = hash_id(child.parent.0.rotate_left(16) ^ last);
                    self.children.place(hash, id as u32);
                }
            }
            ShapeId(id)
        };
        self.shapes[from.0 as usize].recent = (key, next);
        Some(next)
    }
}
