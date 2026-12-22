//! Reader for Blender files: block list, SDNA and typed access to records.
//! Layouts come from the SDNA stored in the file, never from fixed offsets.
use crate::geom::HashMap;
use std::{io::Read, ops::Range, path::Path};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub struct Block {
    pub code: [u8; 4],
    pub addr: u64,
    /// Index into the SDNA structs.
    pub dna: usize,
    pub range: Range<usize>,
    /// The datablock this belongs to. Addresses repeat between datablocks.
    owner: usize,
}

struct Field {
    kind: usize,
    pointer: bool,
    /// Number of elements, 1 for a scalar.
    len: usize,
    offset: usize,
}

struct Struct {
    kind: usize,
    fields: HashMap<String, Field>,
}

struct Dna {
    types: Vec<(String, usize)>,
    structs: Vec<Struct>,
    /// SDNA struct of a type index.
    by_type: HashMap<usize, usize>,
}

pub struct Blend {
    data: Vec<u8>,
    pub blocks: Vec<Block>,
    ids: HashMap<u64, usize>,
    local: HashMap<(usize, u64), usize>,
    dna: Dna,
}

/// One struct instance in the file.
#[derive(Clone, Copy)]
pub struct Rec<'a> {
    file: &'a Blend,
    kind: usize,
    at: usize,
    block: usize,
}

fn le32(b: &[u8], at: usize) -> Result<u32> {
    let s = b.get(at..at + 4).ok_or("truncated file")?;
    Ok(u32::from_le_bytes(s.try_into()?))
}

fn le16(b: &[u8], at: usize) -> Result<usize> {
    let s = b.get(at..at + 2).ok_or("truncated file")?;
    Ok(u16::from_le_bytes(s.try_into()?) as usize)
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// `*next`, `loc[3]`, `mat[4][4]` and `(*fn)()` to (name, is pointer, elements).
fn declarator(raw: &str) -> (String, bool, usize) {
    let pointer = raw.starts_with('*') || raw.starts_with("(*");
    let name: String = raw
        .trim_start_matches(['(', '*'])
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let len = raw
        .split('[')
        .skip(1)
        .filter_map(|s| s.split(']').next()?.parse::<usize>().ok())
        .product();
    (name, pointer, len)
}

impl Dna {
    fn parse(b: &[u8]) -> Result<Self> {
        fn tag(b: &[u8], at: &mut usize, want: &[u8; 4]) -> Result<()> {
            *at = at.next_multiple_of(4);
            if b.get(*at..*at + 4) != Some(want) {
                return Err(format!("SDNA: expected {}", String::from_utf8_lossy(want)).into());
            }
            *at += 4;
            Ok(())
        }
        fn strings(b: &[u8], at: &mut usize) -> Result<Vec<String>> {
            let n = le32(b, *at)? as usize;
            *at += 4;
            (0..n)
                .map(|_| {
                    let s = text(b.get(*at..).ok_or("SDNA: truncated")?);
                    *at += s.len() + 1;
                    Ok(s)
                })
                .collect()
        }
        let mut at = 0;
        tag(b, &mut at, b"SDNA")?;
        tag(b, &mut at, b"NAME")?;
        let names = strings(b, &mut at)?;
        tag(b, &mut at, b"TYPE")?;
        let kinds = strings(b, &mut at)?;
        tag(b, &mut at, b"TLEN")?;
        let mut types = Vec::with_capacity(kinds.len());
        for k in kinds {
            types.push((k, le16(b, at)?));
            at += 2;
        }
        tag(b, &mut at, b"STRC")?;
        let n = le32(b, at)?;
        at += 4;
        let (mut structs, mut by_type) = (vec![], HashMap::default());
        for _ in 0..n {
            let (kind, count) = (le16(b, at)?, le16(b, at + 2)?);
            at += 4;
            let (mut fields, mut offset) = (HashMap::default(), 0);
            for _ in 0..count {
                let (kind, name) = (le16(b, at)?, le16(b, at + 2)?);
                at += 4;
                let (name, pointer, len) =
                    declarator(names.get(name).ok_or("SDNA: bad field name")?);
                let size = if pointer {
                    8
                } else {
                    types.get(kind).ok_or("SDNA: bad field type")?.1
                };
                let field = Field {
                    kind,
                    pointer,
                    len,
                    offset,
                };
                offset += size * len;
                fields.insert(name, field);
            }
            by_type.insert(kind, structs.len());
            structs.push(Struct { kind, fields });
        }
        Ok(Self {
            types,
            structs,
            by_type,
        })
    }

    fn name(&self, s: usize) -> &str {
        &self.types[self.structs[s].kind].0
    }

    fn size(&self, s: usize) -> usize {
        self.types[self.structs[s].kind].1
    }
}

/// Blender writes plain, gzip (before 3.0) or zstd (from 3.0) files.
fn inflate(raw: Vec<u8>) -> Result<Vec<u8>> {
    let mut out = vec![];
    if raw.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(&raw[..]).read_to_end(&mut out)?;
    } else if raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        zstd::stream::read::Decoder::new(&raw[..])?.read_to_end(&mut out)?;
    } else {
        return Ok(raw);
    }
    Ok(out)
}

impl Blend {
    pub fn open(path: &Path) -> Result<Self> {
        Self::parse(std::fs::read(path)?)
    }

    pub fn parse(raw: Vec<u8>) -> Result<Self> {
        let data = inflate(raw)?;
        // Files up to 4.x: "BLENDER", pointer size, byte order, three version digits.
        if data.get(..9) != Some(b"BLENDER-v") {
            return Err("expected a 64-bit little-endian Blender file".into());
        }
        let version: u32 =
            std::str::from_utf8(data.get(9..12).ok_or("truncated file")?)?.parse()?;
        // From 3.6 on, meshes store corner lists and face offsets instead of MLoop and MPoly.
        if version > 305 {
            return Err(format!("Blender {version} files are not supported").into());
        }
        let (mut at, mut blocks, mut dna, mut owner) = (12, vec![], None, 0);
        loop {
            let head = data.get(at..at + 24).ok_or("missing end block")?;
            let code: [u8; 4] = head[..4].try_into()?;
            if &code == b"ENDB" {
                break;
            }
            let len = le32(head, 4)? as usize;
            let range = at + 24..at + 24 + len;
            let body = data.get(range.clone()).ok_or("truncated block")?;
            if &code == b"DNA1" {
                dna = Some(Dna::parse(body)?);
            }
            if &code != b"DATA" {
                owner = blocks.len();
            }
            blocks.push(Block {
                code,
                owner,
                addr: u64::from_le_bytes(head[8..16].try_into()?),
                dna: le32(head, 16)? as usize,
                range,
            });
            at += 24 + len;
        }
        let (mut ids, mut local) = (HashMap::default(), HashMap::default());
        for (i, b) in blocks.iter().enumerate() {
            if &b.code != b"DATA" {
                ids.insert(b.addr, i);
            }
            local.insert((b.owner, b.addr), i);
        }
        Ok(Self {
            data,
            blocks,
            ids,
            local,
            dna: dna.ok_or("no SDNA block")?,
        })
    }

    /// Records of every top-level block with this code, such as `OB`.
    pub fn all(&self, code: &[u8; 2]) -> impl Iterator<Item = Rec<'_>> {
        let code = [code[0], code[1], 0, 0];
        (0..self.blocks.len())
            .filter(move |&i| self.blocks[i].code == code)
            .map(|i| self.rec(i, 0))
    }

    fn rec(&self, block: usize, skip: usize) -> Rec<'_> {
        Rec {
            file: self,
            kind: self.blocks[block].dna,
            at: self.blocks[block].range.start + skip,
            block,
        }
    }
}

impl<'a> Rec<'a> {
    pub fn kind(&self) -> &'a str {
        self.file.dna.name(self.kind)
    }

    /// The address of this record's block, used as the identity of a datablock.
    pub fn addr(&self) -> u64 {
        self.file.blocks[self.block].addr
    }

    /// The block a pointer refers to: this datablock's own data first, then other datablocks.
    fn target(&self, addr: u64) -> Option<usize> {
        let owner = self.file.blocks[self.block].owner;
        let own = self.file.local.get(&(owner, addr));
        own.or_else(|| self.file.ids.get(&addr))
            .copied()
            .filter(|_| addr != 0)
    }

    pub fn follow(&self, name: &str) -> Option<Rec<'a>> {
        Some(self.file.rec(self.target(self.ptr(name))?, 0))
    }

    /// Raw bytes behind a pointer. Array blocks do not always carry the right struct type.
    pub fn bytes(&self, name: &str) -> &'a [u8] {
        self.target(self.ptr(name))
            .map_or(&[], |i| &self.file.data[self.file.blocks[i].range.clone()])
    }

    /// Structs behind a pointer.
    pub fn array(&self, name: &str) -> Vec<Rec<'a>> {
        let Some(i) = self.target(self.ptr(name)) else {
            return vec![];
        };
        let b = &self.file.blocks[i];
        let size = self.file.dna.size(b.dna).max(1);
        (0..b.range.len() / size)
            .map(|k| self.file.rec(i, k * size))
            .collect()
    }

    /// Pointers behind a pointer, such as the material slots.
    pub fn links(&self, name: &str) -> Vec<Option<Rec<'a>>> {
        self.bytes(name)
            .as_chunks()
            .0
            .iter()
            .map(|c| {
                let i = self.target(u64::from_le_bytes(*c))?;
                Some(self.file.rec(i, 0))
            })
            .collect()
    }

    fn field(&self, name: &str) -> &'a Field {
        self.file.dna.structs[self.kind]
            .fields
            .get(name)
            .unwrap_or_else(|| panic!("{} has no field {name}", self.kind()))
    }

    fn raw(&self, f: &Field) -> &'a [u8] {
        let size = if f.pointer {
            8
        } else {
            self.file.dna.types[f.kind].1
        };
        let at = self.at + f.offset;
        &self.file.data[at..at + size * f.len]
    }

    /// Any numeric field, element by element.
    pub fn nums(&self, name: &str) -> Vec<f64> {
        let f = self.field(name);
        let b = self.raw(f);
        let kind = if f.pointer {
            "uint64_t"
        } else {
            &self.file.dna.types[f.kind].0
        };
        macro_rules! read {
            ($t:ty) => {
                b.chunks_exact(size_of::<$t>())
                    .map(|c| <$t>::from_le_bytes(c.try_into().unwrap()) as f64)
                    .collect()
            };
        }
        match kind {
            "float" => read!(f32),
            "double" => read!(f64),
            "int" => read!(i32),
            "short" => read!(i16),
            "ushort" => read!(u16),
            "char" | "int8_t" => read!(i8),
            "uchar" | "uint8_t" => read!(u8),
            "int64_t" => read!(i64),
            "uint64_t" => read!(u64),
            other => panic!("{}.{name} is not numeric: {other}", self.kind()),
        }
    }

    pub fn num(&self, name: &str) -> f64 {
        self.nums(name)[0]
    }

    pub fn int(&self, name: &str) -> i64 {
        self.num(name) as i64
    }

    pub fn ptr(&self, name: &str) -> u64 {
        let f = self.field(name);
        assert!(f.pointer, "{}.{name} is not a pointer", self.kind());
        u64::from_le_bytes(self.raw(f)[..8].try_into().unwrap())
    }

    pub fn str(&self, name: &str) -> String {
        text(self.raw(self.field(name)))
    }

    /// A struct stored inside this one.
    pub fn sub(&self, name: &str) -> Rec<'a> {
        let f = self.field(name);
        Rec {
            file: self.file,
            kind: self.file.dna.by_type[&f.kind],
            at: self.at + f.offset,
            block: self.block,
        }
    }

    /// Elements of a `ListBase`. Modifiers and nurbs begin with their link or with
    /// a `ModifierData` header, so `next` is always the first pointer.
    pub fn list(&self, name: &str) -> Vec<Rec<'a>> {
        let mut out = vec![];
        let mut at = self.sub(name).ptr("first");
        while let Some(i) = self.target(at) {
            let r = self.file.rec(i, 0);
            out.push(r);
            at = u64::from_le_bytes(self.file.data[r.at..r.at + 8].try_into().unwrap());
        }
        out
    }

    /// The datablock name without its two-letter code.
    pub fn id(&self) -> String {
        self.sub("id").str("name").split_off(2)
    }
}
