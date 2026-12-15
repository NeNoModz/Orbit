//! CSV observations from offline candidate compilation. Eligibility, SDK
//! validation and PSO creation are separate from GPU output/timing acceptance.

use super::*;

pub(super) const HEADER: &str = "hash,native_instructions,threads,named_fallback,status,baseline_target_lanes,baseline_bytes,baseline_replaced,candidate_bytes,bindings_equal,validation,pipeline,reason\n";

pub(super) struct Probe {
    hash: String,
    insts: usize,
    threads: u32,
    named: bool,
    status: &'static str,
    baseline_lanes: u32,
    baseline_bytes: Option<usize>,
    baseline_replaced: bool,
    shader: Option<emit::HostShader>,
    bindings: Option<bool>,
    validation: &'static str,
    pipeline: &'static str,
    reason: String,
}

impl Probe {
    pub(super) fn new(
        c: &Container,
        hash: &str,
        native: &NativeProgram,
        program: &ir::Program,
        checks: &mut Checks,
    ) -> Self {
        let mut out = Self {
            hash: hash.to_owned(),
            insts: program.blocks.iter().map(|b| b.insts.len()).sum(),
            threads: 0,
            named: false,
            status: "refused",
            baseline_lanes: checks.baseline_lanes,
            baseline_bytes: None,
            baseline_replaced: false,
            shader: None,
            bindings: None,
            validation: "not_requested",
            pipeline: "not_requested",
            reason: String::new(),
        };
        match emit::pair_audit::candidate(c, native, program) {
            Err(e) => out.reason = e.to_string(),
            Ok(candidate) => {
                out.threads = candidate.threads;
                out.named = candidate.named_fallback;
                out.status = "candidate";
                let mut shader = candidate.shader;
                if checks.validation_requested {
                    out.validation = match &mut checks.validator {
                        Some(v) => match v.validate(&mut shader.dxil) {
                            Ok(()) => "passed",
                            Err(e) => {
                                out.reason = e;
                                "failed"
                            }
                        },
                        None => "unavailable",
                    };
                }
                if checks.pipelines_requested {
                    out.pipeline = if out.validation == "failed" {
                        "not_attempted"
                    } else {
                        match &checks.host {
                            Some((host, _)) => match host.compute_pipeline(&shader) {
                                Ok(_) => "created",
                                Err(e) => {
                                    out.reason = e;
                                    "failed"
                                }
                            },
                            None => "unavailable",
                        }
                    };
                }
                out.shader = Some(shader);
            }
        }
        out
    }

    pub(super) fn baseline(&mut self, baseline: &emit::HostShader, replaced: bool) {
        self.baseline_bytes = Some(baseline.dxil.len());
        self.baseline_replaced = replaced;
        if let Some(s) = &self.shader {
            self.bindings = Some(
                s.stage == baseline.stage
                    && s.user_data == baseline.user_data
                    && s.samplers == baseline.samplers
                    && s.static_samplers == baseline.static_samplers
                    && s.root_cbvs == baseline.root_cbvs
                    && s.root_srvs == baseline.root_srvs
                    && s.root_uavs == baseline.root_uavs
                    && s.root_indexed_views == baseline.root_indexed_views
                    && s.half_views == baseline.half_views
                    && s.constant_reads == baseline.constant_reads
                    && s.slot_views == baseline.slot_views,
            );
        }
    }

    pub(super) fn row(self) -> String {
        let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        [
            self.hash,
            self.insts.to_string(),
            self.threads.to_string(),
            self.named.to_string(),
            self.status.to_owned(),
            self.baseline_lanes.to_string(),
            self.baseline_bytes.map_or(String::new(), |n| n.to_string()),
            self.baseline_replaced.to_string(),
            self.shader
                .as_ref()
                .map_or(String::new(), |s| s.dxil.len().to_string()),
            self.bindings.map_or(String::new(), |v| v.to_string()),
            self.validation.to_owned(),
            self.pipeline.to_owned(),
            self.reason,
        ]
        .iter()
        .map(|s| quote(s))
        .collect::<Vec<_>>()
        .join(",")
    }
}
