//! The record format of training data. `harness.py` reads the same layout.

use shashki::board::Board;

/// One training position, 16 bytes in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Turned so that the side to move is White.
    pub board: Board,
    /// Search score for the side to move.
    pub score: i16,
    /// Final result for the side to move: 1, 0 or -1.
    pub result: i8,
    /// Not from a game but from a search: there is no result, which is then 0.
    pub visited: bool,
}

impl Sample {
    pub const SIZE: usize = 16;

    pub fn to_bytes(self) -> [u8; Sample::SIZE] {
        let mut out = [0; Sample::SIZE];
        out[0..4].copy_from_slice(&self.board.white.to_le_bytes());
        out[4..8].copy_from_slice(&self.board.black.to_le_bytes());
        out[8..12].copy_from_slice(&self.board.kings.to_le_bytes());
        out[12..14].copy_from_slice(&self.score.to_le_bytes());
        out[14] = self.result as u8;
        out[15] = self.visited as u8;
        out
    }

    pub fn from_bytes(b: &[u8; Sample::SIZE]) -> Sample {
        let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Sample {
            board: Board { white: word(0), black: word(4), kings: word(8) },
            score: i16::from_le_bytes([b[12], b[13]]),
            result: b[14] as i8,
            visited: b[15] != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_round_trip() {
        let s = Sample { board: Board { white: 1, black: 0x8000_0000, kings: 1 }, score: -1234, result: -1, visited: false };
        assert_eq!(Sample::from_bytes(&s.to_bytes()), s);
        let s = Sample { result: 0, visited: true, ..s };
        assert_eq!(Sample::from_bytes(&s.to_bytes()), s);
    }
}
