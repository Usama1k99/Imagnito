//! NumPy's `random.seed(n)` followed by `random.shuffle(array)`, and the way back.

use std::sync::mpsc;

const N: usize = 624;
const M: usize = 397;

/// Swaps handled at a time. Their targets fill 128 KiB, which stays in the L2 cache.
const BLOCK: usize = 32 * 1024;
/// How many swaps ahead to ask for memory.
const AHEAD: usize = 24;

#[derive(Clone)]
struct Mt {
    state: [u32; N],
    index: usize,
}

fn twist(upper: u32, lower: u32, far: u32) -> u32 {
    let y = (upper & 0x8000_0000) | (lower & 0x7fff_ffff);
    far ^ (y >> 1) ^ (0x9908_b0df & (y & 1).wrapping_neg())
}

impl Mt {
    fn new(seed: u32) -> Self {
        let mut state = [seed; N];
        for i in 1..N {
            let last = state[i - 1];
            state[i] = 1812433253u32.wrapping_mul(last ^ (last >> 30)).wrapping_add(i as u32);
        }
        Mt { state, index: N }
    }

    fn advance(&mut self) {
        let s = &mut self.state;
        for k in 0..N - M {
            s[k] = twist(s[k], s[k + 1], s[k + M]);
        }
        for k in N - M..N - 1 {
            s[k] = twist(s[k], s[k + 1], s[k + M - N]);
        }
        s[N - 1] = twist(s[N - 1], s[0], s[M - 1]);
        self.index = 0;
    }
}

fn temper(mut y: u32) -> u32 {
    y ^= y >> 11;
    y ^= (y << 7) & 0x9d2c_5680;
    y ^= (y << 15) & 0xefc6_0000;
    y ^ (y >> 18)
}

/// Works out where each swap of the shuffle goes, a block at a time.
#[derive(Clone)]
struct Targets {
    mt: Mt,
    /// The position the next swap is for. The shuffle runs from the last one down to 1.
    next: usize,
}

impl Targets {
    fn new(len: usize, seed: u32) -> Self {
        assert!(len <= u32::MAX as usize, "NumPy draws differently above 32 bits");
        Targets { mt: Mt::new(seed), next: len.saturating_sub(1) }
    }

    /// Fill `out` with the targets for positions `next`, `next - 1`, … and return how many.
    ///
    /// NumPy masks each draw to the fewest bits that hold the position, and draws again
    /// while it is too large. Whether that happens is a coin toss no branch predictor can
    /// call, so every draw is written and only the good ones move the cursor on.
    fn fill(&mut self, out: &mut Block) -> usize {
        let mut count = 0;
        while self.next > 0 && count < BLOCK {
            let mask = u32::MAX >> (self.next as u32).leading_zeros();
            let floor = (mask >> 1) as usize;
            while self.next > floor && count < BLOCK {
                if self.mt.index == N {
                    self.mt.advance();
                }
                // Neither limit can be passed within this many draws.
                let safe = (self.next - floor).min(BLOCK - count).min(N - self.mt.index);
                let (mut position, start) = (self.next as u32, self.mt.index);
                for &raw in &self.mt.state[start..start + safe] {
                    let target = temper(raw) & mask;
                    out[count] = target;
                    let good = target <= position;
                    count += usize::from(good);
                    position -= u32::from(good);
                }
                self.next = position as usize;
                self.mt.index += safe;
            }
        }
        count
    }
}

#[inline(always)]
fn prefetch(data: &[u8], index: usize) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: a prefetch is only a hint, and may name any address.
    unsafe {
        use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        _mm_prefetch::<_MM_HINT_T0>(data.as_ptr().wrapping_add(index).cast());
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = (data, index);
}

type Block = [u32; BLOCK];

/// Hand every block that `draw` makes to `swap`, in order.
///
/// `draw` returns the position of the first swap and how many there are. For anything but
/// small data it runs on its own thread, a few blocks ahead, as it takes about as long as
/// the swapping does.
fn for_each_block(
    len: usize,
    mut draw: impl FnMut(&mut Block) -> Option<(usize, usize)> + Send,
    mut swap: impl FnMut(usize, &[u32]),
) {
    if len <= 2 * BLOCK {
        let mut block = Box::new([0; BLOCK]);
        while let Some((first, count)) = draw(&mut block) {
            swap(first, &block[..count]);
        }
        return;
    }
    let (give_back, spare) = mpsc::channel();
    for _ in 0..4 {
        let _ = give_back.send(Box::new([0; BLOCK]));
    }
    let (send, ready) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while let Ok(mut block) = spare.recv()
                && let Some((first, count)) = draw(&mut block)
                && send.send((first, count, block)).is_ok()
            {}
        });
        for (first, count, block) in ready {
            swap(first, &block[..count]);
            let _ = give_back.send(block);
        }
    });
}

/// `np.random.seed(seed); np.random.shuffle(data)`
pub(crate) fn shuffle(data: &mut [u8], seed: u32) {
    let mut targets = Targets::new(data.len(), seed);
    let draw = move |block: &mut Block| {
        let first = targets.next;
        let count = targets.fill(block);
        (count > 0).then_some((first, count))
    };
    for_each_block(data.len(), draw, |first, block| {
        for (k, &target) in block.iter().enumerate() {
            prefetch(data, block[(k + AHEAD).min(block.len() - 1)] as usize);
            data.swap(first - k, target as usize);
        }
    });
}

/// Undo [`shuffle`] by making the same swaps in the opposite order.
///
/// The generator only runs forwards, so this first runs it through once, noting its state
/// at the start of each block, and then replays the blocks from last to first. The notes
/// take about 2.5 KiB per 32768 bytes of data, where listing every swap would take 128.
pub(crate) fn unshuffle(data: &mut [u8], seed: u32) {
    let mut targets = Targets::new(data.len(), seed);
    let mut starts = Vec::with_capacity(data.len() / BLOCK + 1);
    let mut unused = Box::new([0; BLOCK]);
    while targets.next > 0 {
        starts.push(targets.clone());
        targets.fill(&mut unused);
    }
    drop(unused);
    let draw = move |block: &mut Block| {
        let mut start = starts.pop()?;
        Some((start.next, start.fill(block)))
    };
    for_each_block(data.len(), draw, |first, block| {
        for (k, &target) in block.iter().enumerate().rev() {
            prefetch(data, block[k.saturating_sub(AHEAD)] as usize);
            data.swap(first - k, target as usize);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unshuffle_undoes_shuffle() {
        for len in [0, 1, 2, 3, 255, 256, 257, BLOCK, BLOCK + 1, BLOCK + 2, 5 * BLOCK + 77] {
            let original: Vec<u8> = (0..len).map(|i| (i * 31 + (i >> 8)) as u8).collect();
            let mut data = original.clone();
            shuffle(&mut data, len as u32 ^ 0xdead_beef);
            assert!(len < 200 || data != original);
            unshuffle(&mut data, len as u32 ^ 0xdead_beef);
            assert!(data == original, "{len}");
        }
    }
}
