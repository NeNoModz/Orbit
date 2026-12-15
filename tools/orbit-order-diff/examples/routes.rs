//! Synthetic decisions only. No clocks, devices, SDK calls or live frame capture.
#![forbid(unsafe_code)]

#[path = "routes/temporal.rs"]
mod temporal;

use orbit_renderer::presentation::{Panels, Performance};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    Native,
    XeSs { clarity: bool },
    Fsr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Ordinary,
    IntelProxy,
    Fsr,
    Ngx(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Output {
    Sdr,
    Pq2020,
}

#[derive(Clone, Copy)]
struct Input {
    submitted: Option<u64>,
    temporal_id: Option<u64>,
    reset: bool,
    scale: Scale,
    owner: Owner,
    output: Output,
    negotiated: Option<Output>,
    tearing_supported: bool,
    tearing_disabled: bool,
    panels: Panels,
    screenshot: bool,
    interval_ns: u64,
    // Synthetic time at which the next real frame preempts pending shows.
    catch_up_ns: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    FlipDiscard {
        buffers: u8,
        output: Output,
        tearing: bool,
    },
    Reconstruct(u64, Scale, bool),
    Clarity,
    Scene(u64),
    TagProxy(u64, bool),
    SaveInterface,
    Evaluate(Owner, u8, bool),
    Show {
        generated: Option<u8>,
        offset_ns: u64,
    },
    Skip(u8),
    Interface,
    Diagnostic,
    Settings,
    Performance,
    Screenshot,
    PresentZero(Owner, bool),
}

fn replay(input: Input) -> Result<Vec<Event>, &'static str> {
    let id = input.submitted.ok_or("recording is not a submission")?;
    if (input.scale != Scale::Native || input.owner != Owner::Ordinary)
        && input.temporal_id != Some(id)
    {
        return Err("no matching temporal snapshot");
    }
    if input.negotiated != Some(input.output) {
        return Err("unproven color space");
    }
    let count = match input.owner {
        Owner::Ordinary | Owner::IntelProxy => 0,
        Owner::Fsr => 1,
        Owner::Ngx(0) => return Err("missing generated outputs"),
        Owner::Ngx(n) => n,
    };
    let step = input.interval_ns / (1 + u64::from(count));
    if count > 0 && step == 0 {
        return Err("unrepresentable cadence");
    }
    let tearing = input.tearing_supported && !input.tearing_disabled;
    let mut events = vec![Event::FlipDiscard {
        buffers: 3,
        output: input.output,
        tearing,
    }];
    if input.scale != Scale::Native {
        events.push(Event::Reconstruct(id, input.scale, input.reset));
        if input.scale == (Scale::XeSs { clarity: true }) {
            events.push(Event::Clarity);
        }
    }
    events.push(Event::Scene(id));
    if input.owner == Owner::IntelProxy {
        events.push(Event::TagProxy(id, input.reset));
    }
    if count > 0 {
        events.push(Event::SaveInterface);
        for index in 0..count {
            events.push(Event::Evaluate(
                input.owner,
                index,
                input.reset && index == 0,
            ));
        }
    }
    for index in 0..=count {
        let generated = (index < count).then_some(index);
        let mut offset_ns = step * u64::from(index);
        if let Some(arrival) = input.catch_up_ns
            && offset_ns > arrival
        {
            if generated.is_some() {
                events.push(Event::Skip(index));
                continue;
            }
            offset_ns = arrival;
        }
        events.push(Event::Show {
            generated,
            offset_ns,
        });
        events.push(Event::Interface);
        if count == 0 {
            events.push(Event::Diagnostic);
        }
        if input.panels.settings_visible() {
            events.push(Event::Settings);
        }
        if input.panels.hud().mode != Performance::Hidden {
            events.push(Event::Performance);
        }
        if input.screenshot && generated.is_none() {
            events.push(Event::Screenshot);
        }
        events.push(Event::PresentZero(input.owner, tearing));
    }
    Ok(events)
}

fn fixture(owner: Owner, scale: Scale, output: Output) -> Input {
    let mut panels = Panels::default();
    panels.f10();
    panels.f9();
    Input {
        submitted: Some(7),
        temporal_id: Some(7),
        reset: true,
        scale,
        owner,
        output,
        negotiated: Some(output),
        tearing_supported: true,
        tearing_disabled: false,
        panels,
        screenshot: true,
        interval_ns: 16_666_667,
        catch_up_ns: None,
    }
}

fn main() {
    for input in [
        fixture(Owner::Ordinary, Scale::Native, Output::Sdr),
        fixture(
            Owner::IntelProxy,
            Scale::XeSs { clarity: true },
            Output::Pq2020,
        ),
        fixture(Owner::Fsr, Scale::Fsr, Output::Sdr),
        fixture(Owner::Ngx(3), Scale::Native, Output::Pq2020),
    ] {
        println!(
            "synthetic {:?}: {:?}",
            input.owner,
            replay(temporal::fixture(input)).unwrap()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;

    #[test]
    fn proxy_has_one_application_present_and_no_local_interpolation() {
        let scale = Scale::XeSs { clarity: true };
        let mut input = fixture(Owner::IntelProxy, scale, Output::Pq2020);
        input.tearing_disabled = true;
        assert_eq!(
            replay(input).unwrap(),
            [
                FlipDiscard {
                    buffers: 3,
                    output: Output::Pq2020,
                    tearing: false
                },
                Reconstruct(7, scale, true),
                Clarity,
                Scene(7),
                TagProxy(7, true),
                Show {
                    generated: None,
                    offset_ns: 0
                },
                Interface,
                Diagnostic,
                Settings,
                Performance,
                Screenshot,
                PresentZero(Owner::IntelProxy, false),
            ]
        );
    }

    #[test]
    fn paced_fsr_captures_only_the_kept_picture() {
        let input = fixture(Owner::Fsr, Scale::Fsr, Output::Sdr);
        assert_eq!(
            replay(input).unwrap(),
            [
                FlipDiscard {
                    buffers: 3,
                    output: Output::Sdr,
                    tearing: true
                },
                Reconstruct(7, Scale::Fsr, true),
                Scene(7),
                SaveInterface,
                Evaluate(Owner::Fsr, 0, true),
                Show {
                    generated: Some(0),
                    offset_ns: 0
                },
                Interface,
                Settings,
                Performance,
                PresentZero(Owner::Fsr, true),
                Show {
                    generated: None,
                    offset_ns: 8_333_333
                },
                Interface,
                Settings,
                Performance,
                Screenshot,
                PresentZero(Owner::Fsr, true),
            ]
        );
    }

    #[test]
    fn catch_up_preserves_kept_picture_and_resets_first_evaluation_only() {
        let owner = Owner::Ngx(3);
        let mut input = fixture(owner, Scale::Native, Output::Sdr);
        input.catch_up_ns = Some(5_000_000);
        let events = replay(input).unwrap();
        let timing: Vec<_> = events
            .into_iter()
            .filter(|e| matches!(e, Evaluate(..) | Show { .. } | Skip(_) | Screenshot))
            .collect();
        assert_eq!(
            timing,
            [
                Evaluate(owner, 0, true),
                Evaluate(owner, 1, false),
                Evaluate(owner, 2, false),
                Show {
                    generated: Some(0),
                    offset_ns: 0
                },
                Show {
                    generated: Some(1),
                    offset_ns: 4_166_666
                },
                Skip(2),
                Show {
                    generated: None,
                    offset_ns: 5_000_000
                },
                Screenshot,
            ]
        );
    }

    #[test]
    fn refuse_incomplete_evidence_before_planning() {
        let base = fixture(Owner::Ngx(1), Scale::Native, Output::Pq2020);
        for bad in [
            Input {
                submitted: None,
                ..base
            },
            Input {
                temporal_id: Some(8),
                ..base
            },
            Input {
                negotiated: None,
                ..base
            },
            Input {
                negotiated: Some(Output::Sdr),
                ..base
            },
            Input {
                interval_ns: 1,
                ..base
            },
            Input {
                owner: Owner::Ngx(0),
                ..base
            },
        ] {
            assert!(replay(bad).is_err());
        }
    }
}
