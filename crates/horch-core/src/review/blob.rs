const BLOCK: usize = 64;

pub fn blob_sha(content: &[u8]) -> String {
    let mut object = format!("blob {}\0", content.len()).into_bytes();
    object.extend_from_slice(content);
    sha1(&object)
        .iter()
        .map(|word| format!("{word:08x}"))
        .collect()
}

fn sha1(message: &[u8]) -> [u32; 5] {
    let mut state = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    for block in padded(message).chunks_exact(BLOCK) {
        compress(&mut state, block);
    }
    state
}

fn padded(message: &[u8]) -> Vec<u8> {
    let bits = (message.len() as u64).wrapping_mul(8);
    let mut out = message.to_vec();
    out.push(0x80);
    while out.len() % BLOCK != BLOCK - 8 {
        out.push(0);
    }
    out.extend_from_slice(&bits.to_be_bytes());
    out
}

fn schedule(block: &[u8]) -> [u32; 80] {
    let mut words = [0u32; 80];
    for (word, bytes) in words.iter_mut().zip(block.chunks_exact(4)) {
        *word = bytes
            .iter()
            .fold(0, |acc, byte| (acc << 8) | u32::from(*byte));
    }
    for i in 16..80 {
        words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
    }
    words
}

fn round_mix(i: usize, b: u32, c: u32, d: u32) -> u32 {
    match i / 20 {
        0 => ((b & c) | (!b & d)).wrapping_add(0x5a82_7999),
        1 => (b ^ c ^ d).wrapping_add(0x6ed9_eba1),
        2 => ((b & c) | (b & d) | (c & d)).wrapping_add(0x8f1b_bcdc),
        _ => (b ^ c ^ d).wrapping_add(0xca62_c1d6),
    }
}

fn compress(state: &mut [u32; 5], block: &[u8]) {
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, word) in schedule(block).into_iter().enumerate() {
        let next = a
            .rotate_left(5)
            .wrapping_add(round_mix(i, b, c, d))
            .wrapping_add(e)
            .wrapping_add(word);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
    }
    for (slot, value) in state.iter_mut().zip([a, b, c, d, e]) {
        *slot = slot.wrapping_add(value);
    }
}

#[cfg(test)]
mod tests {
    use super::blob_sha;

    #[test]
    fn story_28_blob_sha_equals_git_hash_object() {
        assert_eq!(blob_sha(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(
            blob_sha(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    #[test]
    fn story_28_blob_sha_is_correct_around_the_block_size() {
        for (len, sha) in [
            (55, "d1985ddc2983785702b9a90effd5aff2f7cfdca4"),
            (56, "1f973e890f52da1f22fa7e5620a628bc4ee74cb3"),
            (64, "71b7a71962774fa5c721e1163f935cb61a0e09e6"),
            (1000, "a50be72b20f0e3f078d252e8e56b11b4bec67509"),
        ] {
            assert_eq!(blob_sha(&vec![b'a'; len]), sha, "{len} bytes");
        }
    }
}
