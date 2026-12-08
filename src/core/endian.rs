












use std::io::{self, Read, Write};



pub trait ByteOrder: Copy {
    fn read_u16(buf: &[u8]) -> u16;
    fn read_u24(buf: &[u8]) -> u32;
    fn read_u32(buf: &[u8]) -> u32;
    fn write_u16(buf: &mut [u8], n: u16);
    fn write_u24(buf: &mut [u8], n: u32);
    fn write_u32(buf: &mut [u8], n: u32);
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LittleEndian;


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BigEndian;








impl ByteOrder for LittleEndian {
    fn read_u16(buf: &[u8]) -> u16 {
        let [b0, b1] = *buf.first_chunk::<2>().unwrap_or(&[0, 0]);
        u16::from_le_bytes([b0, b1])
    }
    fn read_u24(buf: &[u8]) -> u32 {
        let [b0, b1, b2] = *buf.first_chunk::<3>().unwrap_or(&[0, 0, 0]);
        u32::from_le_bytes([b0, b1, b2, 0])
    }
    fn read_u32(buf: &[u8]) -> u32 {
        let [b0, b1, b2, b3] = *buf.first_chunk::<4>().unwrap_or(&[0, 0, 0, 0]);
        u32::from_le_bytes([b0, b1, b2, b3])
    }
    fn write_u16(buf: &mut [u8], n: u16) {
        if let Some(dst) = buf.first_chunk_mut::<2>() {
            *dst = n.to_le_bytes();
        }
    }
    fn write_u24(buf: &mut [u8], n: u32) {
        let bytes = n.to_le_bytes();
        if let (Some(dst), Some(src)) = (buf.first_chunk_mut::<3>(), bytes.first_chunk::<3>()) {
            dst.copy_from_slice(src);
        }
    }
    fn write_u32(buf: &mut [u8], n: u32) {
        if let Some(dst) = buf.first_chunk_mut::<4>() {
            *dst = n.to_le_bytes();
        }
    }
}

impl ByteOrder for BigEndian {
    fn read_u16(buf: &[u8]) -> u16 {
        let [b0, b1] = *buf.first_chunk::<2>().unwrap_or(&[0, 0]);
        u16::from_be_bytes([b0, b1])
    }
    fn read_u24(buf: &[u8]) -> u32 {
        let [b0, b1, b2] = *buf.first_chunk::<3>().unwrap_or(&[0, 0, 0]);
        u32::from_be_bytes([0, b0, b1, b2])
    }
    fn read_u32(buf: &[u8]) -> u32 {
        let [b0, b1, b2, b3] = *buf.first_chunk::<4>().unwrap_or(&[0, 0, 0, 0]);
        u32::from_be_bytes([b0, b1, b2, b3])
    }
    fn write_u16(buf: &mut [u8], n: u16) {
        if let Some(dst) = buf.first_chunk_mut::<2>() {
            *dst = n.to_be_bytes();
        }
    }
    fn write_u24(buf: &mut [u8], n: u32) {
        let bytes = n.to_be_bytes();
        if let (Some(dst), Some(src)) = (buf.first_chunk_mut::<3>(), bytes.last_chunk::<3>()) {
            dst.copy_from_slice(src);
        }
    }
    fn write_u32(buf: &mut [u8], n: u32) {
        if let Some(dst) = buf.first_chunk_mut::<4>() {
            *dst = n.to_be_bytes();
        }
    }
}


pub trait ReadBytesExt: Read {
    fn read_u8(&mut self) -> io::Result<u8> {
        let mut buf = [0u8; 1];
        self.read_exact(&mut buf)?;
        Ok(buf[0])
    }

    fn read_u16<T: ByteOrder>(&mut self) -> io::Result<u16> {
        let mut buf = [0u8; 2];
        self.read_exact(&mut buf)?;
        Ok(T::read_u16(&buf))
    }

    
    
    fn read_u24<T: ByteOrder>(&mut self) -> io::Result<u32> {
        let mut buf = [0u8; 3];
        self.read_exact(&mut buf)?;
        Ok(T::read_u24(&buf))
    }

    fn read_u32<T: ByteOrder>(&mut self) -> io::Result<u32> {
        let mut buf = [0u8; 4];
        self.read_exact(&mut buf)?;
        Ok(T::read_u32(&buf))
    }

    fn read_i32<T: ByteOrder>(&mut self) -> io::Result<i32> {
        Ok(self.read_u32::<T>()? as i32)
    }
}

impl<R: Read + ?Sized> ReadBytesExt for R {}


pub trait WriteBytesExt: Write {
    fn write_u8(&mut self, n: u8) -> io::Result<()> {
        self.write_all(&[n])
    }

    fn write_u16<T: ByteOrder>(&mut self, n: u16) -> io::Result<()> {
        let mut buf = [0u8; 2];
        T::write_u16(&mut buf, n);
        self.write_all(&buf)
    }

    fn write_u24<T: ByteOrder>(&mut self, n: u32) -> io::Result<()> {
        let mut buf = [0u8; 3];
        T::write_u24(&mut buf, n);
        self.write_all(&buf)
    }

    fn write_u32<T: ByteOrder>(&mut self, n: u32) -> io::Result<()> {
        let mut buf = [0u8; 4];
        T::write_u32(&mut buf, n);
        self.write_all(&buf)
    }

    fn write_i32<T: ByteOrder>(&mut self, n: i32) -> io::Result<()> {
        self.write_u32::<T>(n as u32)
    }
}

impl<W: Write + ?Sized> WriteBytesExt for W {}

