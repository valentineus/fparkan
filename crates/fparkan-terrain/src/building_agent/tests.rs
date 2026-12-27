use super::*;

const BUILDING: u32 = 0x10000;
const AGENT: u32 = 0x20000;
const TABLE: u32 = 0x30000;
const NEXT_TABLE: u32 = 0x31000;
const IMAGE: u32 = 0x1000_0000;

#[derive(Default)]
struct Calls {
    queries: Vec<(u32, u32, u32, u32)>,
    diagnostics: Vec<AgentDiagnostic>,
    fail: Option<u32>,
    query_error: Option<u32>,
    stop: bool,
}

impl BuildingAgentCalls for Calls {
    type Error = u32;

    fn query(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        method: u32,
        iid: u32,
        destination: u32,
    ) -> Result<u32, u32> {
        self.queries.push((receiver, method, iid, destination));
        // The next virtual call must observe the new table.
        heap.set_word(AGENT, NEXT_TABLE, 0);
        if self.query_error == Some(iid) {
            return Err(0xbad0);
        }
        if self.fail == Some(iid) {
            heap.set_word(destination, 0xdead_beef, 0);
            return Ok(0);
        }
        heap.set_word(destination, 0x40000 + iid, 0);
        Ok(0x100)
    }

    fn diagnostic_4fe60(&mut self, _: &mut Heap, diagnostic: AgentDiagnostic) -> Result<(), u32> {
        self.diagnostics.push(diagnostic);
        if self.stop {
            Err(0xbad1)
        } else {
            Ok(())
        }
    }
}

fn heap() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0xaaaa_aaaa; 0x118 / 4]);
    heap.blocks.insert(AGENT, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0x1111]);
    heap.blocks.insert(NEXT_TABLE, vec![0x2222]);
    heap
}

#[test]
fn publication_reloads_dispatch_and_keeps_the_loaded_agent() {
    let mut heap = heap();
    let mut calls = Calls::default();
    publish_agent_329c1(&mut heap, &mut calls, BUILDING, AGENT, IMAGE).unwrap();
    let expected = [
        (6, 0x30),
        (0x18, 0x2c),
        (0xb, 0x24),
        (0xa, 0x28),
        (0xd, 0x20),
        (0x20, 0x38),
        (0x202, 0x3c),
        (0x16, 0x40),
    ];
    for (i, (iid, offset)) in expected.into_iter().enumerate() {
        assert_eq!(
            calls.queries[i],
            (
                AGENT,
                if i == 0 { 0x1111 } else { 0x2222 },
                iid,
                BUILDING + offset
            )
        );
        assert_eq!(heap.word(BUILDING + offset, 0), 0x40000 + iid);
    }
    assert!(calls.diagnostics.is_empty());
    assert_eq!(heap.word(BUILDING + 0x34, 0), AGENT);
    assert_eq!(heap.word(BUILDING + 0x48, 0), 0);
    assert_eq!(heap.word(BUILDING + 0x44, 0), 0);
}

#[test]
fn diagnostic_stop_preserves_partial_output_and_returning_handler_resumes() {
    for stop in [true, false] {
        let mut heap = heap();
        let mut calls = Calls {
            fail: Some(0x18),
            stop,
            ..Calls::default()
        };
        let result = publish_agent_329c1(&mut heap, &mut calls, BUILDING, AGENT, IMAGE);
        assert_eq!(
            calls.diagnostics,
            [AgentDiagnostic {
                site: 0x32a0c,
                ecx: IMAGE + 0x6a3fc,
                edx: IMAGE + 0x6c72c,
                argument: IMAGE + 0x6c6dc
            }]
        );
        assert_eq!(heap.word(BUILDING + 0x30, 0), 0x40006);
        assert_eq!(heap.word(BUILDING + 0x2c, 0), 0xdead_beef);
        if stop {
            assert_eq!(
                result,
                Err(AgentPublicationError::Call {
                    site: 0x32a0c,
                    error: 0xbad1,
                })
            );
            assert_eq!(calls.queries.len(), 2);
            assert_eq!(heap.word(BUILDING + 0x34, 0), 0xaaaa_aaaa);
            assert_eq!(heap.word(BUILDING + 0x48, 0), 0xaaaa_aaaa);
        } else {
            result.unwrap();
            assert_eq!(calls.queries.len(), 8);
            assert_eq!(heap.word(BUILDING + 0x34, 0), AGENT);
        }
    }
}

#[test]
fn null_agent_stops_at_the_first_read() {
    let mut heap = heap();
    let mut calls = Calls::default();
    assert_eq!(
        publish_agent_329c1(&mut heap, &mut calls, BUILDING, 0, IMAGE),
        Err(AgentPublicationError::Access {
            site: 0x329c3,
            address: 0
        })
    );
    assert!(calls.queries.is_empty());
    assert_eq!(heap.word(BUILDING + 0x34, 0), 0xaaaa_aaaa);
}

#[test]
fn every_failed_query_calls_its_own_diagnostic() {
    let cases = [
        (6, 0x329e5, 0x6c6f4),
        (0x18, 0x32a0c, 0x6c6dc),
        (0x0b, 0x32a33, 0x6c6c0),
        (0x0a, 0x32a5a, 0x6c6a4),
        (0x0d, 0x32a81, 0x6c684),
        (0x20, 0x32aa8, 0x6c668),
        (0x202, 0x32acf, 0x6c648),
        (0x16, 0x32af6, 0x6c628),
    ];
    for (index, (iid, site, argument)) in cases.into_iter().enumerate() {
        for stop in [false, true] {
            let mut heap = heap();
            let mut calls = Calls {
                fail: Some(iid),
                stop,
                ..Calls::default()
            };
            let result = publish_agent_329c1(&mut heap, &mut calls, BUILDING, AGENT, IMAGE);
            assert_eq!(
                calls.diagnostics,
                [AgentDiagnostic {
                    site,
                    ecx: IMAGE + 0x6a3fc,
                    edx: IMAGE + 0x6c72c,
                    argument: IMAGE + argument,
                }]
            );
            assert_eq!(calls.queries.len(), if stop { index + 1 } else { 8 });
            assert_eq!(
                result,
                if stop {
                    Err(AgentPublicationError::Call {
                        site,
                        error: 0xbad1,
                    })
                } else {
                    Ok(())
                }
            );
            assert_eq!(
                heap.word(BUILDING + 0x34, 0),
                if stop { 0xaaaa_aaaa } else { AGENT }
            );
        }
        let invokes = [
            0x329d0, 0x329f7, 0x32a1e, 0x32a45, 0x32a6c, 0x32a93, 0x32aba, 0x32ae1,
        ];
        let mut heap = heap();
        let mut calls = Calls {
            query_error: Some(iid),
            ..Calls::default()
        };
        assert_eq!(
            publish_agent_329c1(&mut heap, &mut calls, BUILDING, AGENT, IMAGE),
            Err(AgentPublicationError::Call {
                site: invokes[index],
                error: 0xbad0
            })
        );
        assert_eq!(calls.queries.len(), index + 1);
        assert!(calls.diagnostics.is_empty());
    }
}

#[test]
fn dispatch_reads_unaligned_words_and_reports_the_first_missing_byte() {
    let mut heap = Heap::default();
    heap.blocks.insert(AGENT, vec![0x4433_2211, 0x8877_6655]);
    assert_eq!(read::<()>(&heap, AGENT + 1, 0x329c3), Ok(0x5544_3322));
    assert_eq!(
        read::<()>(&heap, AGENT + 6, 0x329c3),
        Err(AgentPublicationError::Access {
            site: 0x329c3,
            address: AGENT + 8
        })
    );
}
