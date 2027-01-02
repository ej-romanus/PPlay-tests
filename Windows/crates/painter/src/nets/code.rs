//! The networks' shaders as the graphics card takes them. They are made ahead by `shaders/nets/build.sh`, because the compiler for them takes minutes.

use std::io::Read;

static CODE: &[u8] = include_bytes!("../../shaders/nets/code.bin");

/// One of them by [`super::plan::Program::key`].
pub fn find(key: u64) -> Option<Vec<u8>> {
    let count = u32::from_le_bytes(CODE.get(4..8)?.try_into().ok()?) as usize;
    let (table, bodies) = CODE.get(8..)?.split_at_checked(count * 20)?;
    let entry = |number: usize| &table[number * 20..number * 20 + 20];
    let own = |number: usize| u64::from_le_bytes(entry(number)[..8].try_into().unwrap_or_default());
    // They are in the order of their keys.
    let (mut low, mut high) = (0, count);
    while low < high { let middle = (low + high) / 2; if own(middle) < key { low = middle + 1 } else { high = middle } }
    if low == count || own(low) != key { return None }
    let [start, packed, size] = std::array::from_fn(|one| u32::from_le_bytes(entry(low)[8 + one * 4..12 + one * 4].try_into().unwrap_or_default()) as usize);
    let mut made = Vec::with_capacity(size);
    flate2::read::DeflateDecoder::new(bodies.get(start..start + packed)?).read_to_end(&mut made).ok()?;
    (made.len() == size).then_some(made)
}

/// What [`find`] reads.
#[cfg(all(test, windows))]
pub fn pack(mut all: Vec<(u64, Vec<u8>)>) -> Vec<u8> {
    use std::io::Write;
    all.sort_by_key(|one| one.0);
    let (mut made, mut bodies) = ([b"PPC1".as_slice(), &(all.len() as u32).to_le_bytes()].concat(), Vec::new());
    for (key, code) in &all {
        let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        let packed = packer.write_all(code).and_then(|()| packer.finish()).expect("written to memory");
        made.extend(key.to_le_bytes());
        for number in [bodies.len(), packed.len(), code.len()] { made.extend((number as u32).to_le_bytes()) }
        bodies.extend(packed);
    }
    made.extend(bodies);
    made
}
