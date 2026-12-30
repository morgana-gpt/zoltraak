// @generated compiled witness groups.
use zoltraak_witness_runtime as zoltraak_witness;
use zoltraak_witness::{NativeError, cached::{Event, RegisterCache}};

pub struct Component(RegisterCache);

impl Component {
    pub fn new(args: [u64; 2]) -> Self {
        let cache = RegisterCache::new(20, &[0..2, 4..5], &[
            &[0],
            &[0, 1],
            &[0],
            &[0, 1],
        ]);
        let mut cache = cache;
        cache.request(0);
        cache.supply(0, &args).expect("fixed-size arguments");
        Self(cache)
    }

    pub fn supply(&mut self, reply: usize, words: &[u64]) -> Result<(), NativeError> {
        self.0.supply(reply, words)
    }

    pub fn advance(&mut self) -> Result<Vec<Event>, NativeError> {
        let mut events = Vec::new();
        while let Some(group) = self.0.pop_ready() {
            match group {
                0 => {
                    let r = self.0.registers();
                    r[2] = u64::from((r[0] as u32).wrapping_add(r[1] as u32));
                }
                1 => {
                    let r = self.0.registers();
                    r[5] = u64::from((r[4] as u32).wrapping_add(r[0] as u32));
                    r[6] = r[5].rotate_left(32);
                    r[3] = r[2] ^ r[6];
                    r[7] = u64::from((r[5] as u32).wrapping_add(r[1] as u32));
                    r[8] = r[7] ^ 0u64;
                    r[9] = (zoltraak_witness::K(r[7]) * zoltraak_witness::K(7u64)).0;
                    r[10] = u64::from((r[7] as u32).wrapping_add(r[2] as u32));
                    r[11] = r[10] ^ 0u64;
                    r[12] = r[10] ^ 0u64;
                    r[13] = r[5] ^ 0u64;
                    r[14] = r[12] & r[13];
                    r[16] = u64::from((r[14] as u32).wrapping_add(r[7] as u32));
                    r[17] = r[16] ^ 0u64;
                }
                2 => {
                    {
                        let r = self.0.registers();
                        let args = vec![r[2]];
                        let event = Event::Call { target: u32::try_from(10u64).map_err(|_| NativeError::InvalidTarget)?, arguments: args, reply: 1, reply_words: 1 };
                        self.0.request(1);
                        events.push(event);
                    }
                    let value = self.0.registers()[2];
                    events.push(Event::ReturnedWord { index: 0, value });
                }
                3 => {
                    let value = self.0.registers()[5];
                    events.push(Event::ReturnedWord { index: 1, value });
                    let value = self.0.registers()[7];
                    events.push(Event::ReturnedWord { index: 2, value });
                    let value = self.0.registers()[9];
                    events.push(Event::ReturnedWord { index: 3, value });
                    let value = self.0.registers()[10];
                    events.push(Event::ReturnedWord { index: 4, value });
                    let value = self.0.registers()[14];
                    events.push(Event::ReturnedWord { index: 5, value });
                    let value = self.0.registers()[16];
                    events.push(Event::ReturnedWord { index: 6, value });
                    let r = self.0.registers();
                    events.push(Event::CommittedFrame { component: 9, words: [0, 1, 3, 4, 8, 11, 18, 19, 12, 13, 14, 15, 17, 9].into_iter().map(|i| r[i]).collect() });
                }
                _ => unreachable!("compiled group ID"),
            }
        }
        Ok(events)
    }
}
