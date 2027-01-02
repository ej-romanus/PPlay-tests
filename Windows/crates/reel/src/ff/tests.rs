use super::*;

#[test]
fn the_numbers_are_those_of_the_headers() {
    assert_eq!((ENDED, STOPPED, BROKEN_DATA), (-541478725, -1414092869, -1094995529));
    assert_eq!(words(ENDED), "End of file");
    assert_eq!(fault(STOPPED, "x"), Fault::Stopped);
    assert_eq!(is_ready(), Ok(()));
}

#[test]
fn packets_share_their_bytes_until_one_changes_them() {
    let mut packet = Packet::from_bytes(b"picture");
    let other = packet.clone();
    assert_eq!(packet.bytes().as_ptr(), other.bytes().as_ptr());
    packet.bytes_mut().unwrap()[0] = b'P';
    assert_eq!((packet.bytes(), other.bytes()), (&b"Picture"[..], &b"picture"[..]));
    packet.shorten(3);
    assert_eq!(packet.bytes(), b"Pic");
    packet.add_side_data(ffi::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA, b"new");
    assert_eq!(packet.side_data(ffi::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA), Some(&b"new"[..]));
    let taken = packet.take();
    assert!(packet.is_empty() && taken.bytes() == b"Pic");
    assert!(Packet::from_bytes(&[]).is_empty());
}

#[test]
fn a_setup_goes_to_other_threads() {
    let setup = Parameters::made(|raw| { raw.codec_id = ffi::AVCodecID::AV_CODEC_ID_HEVC; raw.width = 3840 }).with_extra(&[1, 2, 3]);
    let other = setup.changed(|raw| raw.width = 1920);
    std::thread::spawn(move || assert_eq!((other.extra(), other.raw().width), (&[1u8, 2, 3][..], 1920))).join().unwrap();
    assert_eq!(setup.raw().width, 3840);
    assert!(setup.side_data(0).is_none());
}

#[test]
fn options_come_back() {
    let options = Dictionary::new().with("probesize", 1000000).with("x", "y");
    assert_eq!(options.get("x").as_deref(), Some("y"));
    assert_eq!(options.all().len(), 2);
}

/// Bytes that come a few at a time.
struct Slow(Vec<u8>, usize);
impl Reads for Slow {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, c_int> {
        let count = into.len().min(7).min(self.0.len() - self.1);
        into[..count].copy_from_slice(&self.0[self.1..self.1 + count]);
        self.1 += count;
        Ok(count)
    }
    fn jump(&mut self, to: u64) -> Result<(), c_int> { self.1 = to as usize; Ok(()) }
    fn length(&mut self) -> Option<u64> { Some(self.0.len() as u64) }
}

#[test]
fn a_locked_piece_is_opened() {
    // openssl enc -aes-128-cbc -K 000102030405060708090a0b0c0d0e0f -iv 0f0e0d0c0b0a09080706050403020100
    let locked = [0xad, 0x08, 0xf7];
    assert!(aes::Unlocked::new(Box::new(Slow(locked.to_vec(), 0)), "00", "00").is_err());
    let key = "000102030405060708090a0b0c0d0e0f";
    let start = "0f0e0d0c0b0a09080706050403020100";
    let locked = include_bytes!("locked.bin");
    let mut unlocked = aes::Unlocked::new(Box::new(Slow(locked.to_vec(), 0)), key, start).unwrap();
    let (mut all, mut some) = (Vec::new(), [0; 11]);
    loop { let count = unlocked.read(&mut some).unwrap(); if count == 0 { break } all.extend_from_slice(&some[..count]) }
    assert_eq!(all, b"A piece of a live stream that only those with the key may see.\n");
}

#[test]
fn what_is_no_film_says_so() {
    let open = |reads| FormatContext::open("x", Some(reads), None, Box::new(|| false), None, Dictionary::new(), |_| {});
    assert!(open(Box::new(Slow(vec![0; 5000], 0))).is_err());
    struct Falls;
    impl Reads for Falls {
        fn read(&mut self, _: &mut [u8]) -> Result<usize, c_int> { panic!("on purpose") }
        fn jump(&mut self, _: u64) -> Result<(), c_int> { Ok(()) }
        fn length(&mut self) -> Option<u64> { None }
    }
    assert!(open(Box::new(Falls)).is_err());
}
