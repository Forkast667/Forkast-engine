//! Executor body shared by all host versions. The macro is expanded once per
//! linked `soroban-env-host`, because their types are distinct.

macro_rules! host_executor {
    ($module:ident, $host:ident) => {
        pub(crate) mod $module {
            use super::{Execution, Invocation, Violation};
            use crate::error::{Error, Result};
            use crate::settings::NetworkSettings;
            use $host::budget::Budget;
            use $host::e2e_invoke::{
                entry_size_for_rent, extract_rent_changes, invoke_host_function,
                TtlLedgerEntryMeta,
            };
            use $host::fees::{
                compute_rent_fee, compute_rent_write_fee_per_1kb, compute_transaction_resource_fee,
                FeeConfiguration, RentFeeConfiguration, RentWriteFeeConfiguration,
                TransactionResources,
            };
            use $host::vm::VersionedContractCodeCostInputs;
            use $host::xdr::{
                ContractCodeEntryExt, ContractCostParams, ContractCostType, LedgerEntry,
                LedgerEntryData, Limits, ReadXdr,
            };
            use $host::{Host, HostError, LedgerInfo, ModuleCache};

            fn setup(err: HostError) -> Error {
                Error::Host(format!("{:?}", err.error))
            }

            fn cost_params(params: &stellar_xdr::ContractCostParams) -> Result<ContractCostParams> {
                let bytes = super::cost_params_xdr(params, ContractCostType::variants().len())?;
                ContractCostParams::from_xdr(bytes, Limits::none())
                    .map_err(|e| Error::Settings(format!("cost parameters: {e}")))
            }

            pub(crate) fn execute(
                protocol: u32,
                settings: &NetworkSettings,
                inv: &Invocation,
            ) -> Result<Execution> {
                let compute = settings.compute()?;
                let cpu_params = cost_params(settings.cpu_params()?)?;
                let mem_params = cost_params(settings.mem_params()?)?;
                let budget = |cpu: u64, mem: u64| {
                    Budget::try_from_configs(cpu, mem, cpu_params.clone(), mem_params.clone())
                        .map_err(setup)
                };

                // Setup work (module compilation, entry sizing) is not charged to
                // the transaction, matching stellar-core's shared module cache.
                let scratch = budget(u64::MAX, u64::MAX)?;
                let compiler =
                    Host::with_storage_and_budget(Default::default(), budget(u64::MAX, u64::MAX)?);
                let cache = ModuleCache::new(&compiler).map_err(setup)?;
                let mut inputs = Vec::with_capacity(inv.entries.len());
                for input in &inv.entries {
                    let mut ttl = None;
                    if let Some(bytes) = &input.entry {
                        let entry = LedgerEntry::from_xdr(bytes, Limits::none())
                            .map_err(|e| Error::Host(format!("ledger entry: {e}")))?;
                        if let Some(live_until_ledger) = input.live_until {
                            ttl = Some(TtlLedgerEntryMeta {
                                live_until_ledger,
                                entry_size_for_rent: entry_size_for_rent(
                                    &scratch,
                                    &entry,
                                    bytes.len() as u32,
                                )
                                .map_err(setup)?,
                            });
                        }
                        if let LedgerEntryData::ContractCode(code) = &entry.data {
                            let cost_inputs = match &code.ext {
                                ContractCodeEntryExt::V0 => VersionedContractCodeCostInputs::V0 {
                                    wasm_bytes: code.code.len(),
                                },
                                ContractCodeEntryExt::V1(v1) => {
                                    VersionedContractCodeCostInputs::V1(v1.cost_inputs.clone())
                                }
                            };
                            // A module this host cannot parse fails again, and
                            // is reported, when the invocation loads it.
                            let _ = cache.parse_and_cache_module(
                                &compiler,
                                protocol,
                                &code.hash,
                                &code.code,
                                cost_inputs,
                            );
                        }
                    }
                    inputs.push((input.entry.as_ref(), ttl));
                }

                let archival = settings.archival()?;
                let ledger_info = LedgerInfo {
                    protocol_version: protocol,
                    sequence_number: inv.sequence,
                    timestamp: inv.close_time,
                    network_id: inv.network_id,
                    base_reserve: inv.base_reserve,
                    min_temp_entry_ttl: archival.min_temporary_ttl,
                    min_persistent_entry_ttl: archival.min_persistent_ttl,
                    max_entry_ttl: archival.max_entry_ttl,
                };
                let metered = budget(
                    u64::from(inv.declared.instructions),
                    u64::from(compute.tx_memory_limit),
                )?;
                let seed = inv.prng_seed.to_vec();
                let mut diagnostics = Vec::new();
                let outcome = invoke_host_function(
                    &metered,
                    false,
                    &inv.host_function,
                    &inv.resources,
                    &inv.restored_rw_indices,
                    &inv.source_account,
                    inv.auth.iter(),
                    ledger_info,
                    inputs.into_iter(),
                    &seed,
                    &mut diagnostics,
                    None,
                    Some(cache),
                );

                let mut run = Execution {
                    cpu: metered.get_cpu_insns_consumed().map_err(setup)?,
                    mem: metered.get_mem_bytes_consumed().map_err(setup)?,
                    ..Execution::default()
                };

                let ledger_cost = settings.ledger_cost()?;
                let ledger_cost_ext = settings.ledger_cost_ext()?;
                let events_cfg = settings.events()?;
                let bandwidth = settings.bandwidth()?;
                let fee_config = FeeConfiguration {
                    fee_per_instruction_increment: compute.fee_rate_per_instructions_increment,
                    fee_per_disk_read_entry: ledger_cost.fee_disk_read_ledger_entry,
                    fee_per_write_entry: ledger_cost.fee_write_ledger_entry,
                    fee_per_disk_read_1kb: ledger_cost.fee_disk_read1_kb,
                    fee_per_write_1kb: ledger_cost_ext.fee_write1_kb,
                    fee_per_historical_1kb: settings.historical()?.fee_historical1_kb,
                    fee_per_contract_event_1kb: events_cfg.fee_contract_events1_kb,
                    fee_per_transaction_size_1kb: bandwidth.fee_tx_size1_kb,
                };
                let resources = |instructions: u32, write_bytes: u32, events_size: u32| {
                    TransactionResources {
                        instructions,
                        disk_read_entries: inv.disk_read_entries,
                        write_entries: inv.write_entries,
                        disk_read_bytes: inv.declared.disk_read_bytes,
                        write_bytes,
                        contract_events_size_bytes: events_size,
                        transaction_size_bytes: inv.tx_size,
                    }
                };
                let (declared_fee, _) = compute_transaction_resource_fee(
                    &resources(inv.declared.instructions, inv.declared.write_bytes, 0),
                    &fee_config,
                );

                // Admission rules a validator applies before running the transaction.
                let limits: [(&str, i64, i64); 6] = [
                    (
                        "instructions",
                        inv.declared.instructions.into(),
                        compute.tx_max_instructions,
                    ),
                    (
                        "write bytes",
                        inv.declared.write_bytes.into(),
                        ledger_cost.tx_max_write_bytes.into(),
                    ),
                    (
                        "disk read bytes",
                        inv.declared.disk_read_bytes.into(),
                        ledger_cost.tx_max_disk_read_bytes.into(),
                    ),
                    (
                        "written entries",
                        inv.write_entries.into(),
                        ledger_cost.tx_max_write_ledger_entries.into(),
                    ),
                    (
                        "footprint entries",
                        inv.footprint_entries.into(),
                        ledger_cost_ext.tx_max_footprint_entries.into(),
                    ),
                    (
                        "transaction size",
                        inv.tx_size.into(),
                        bandwidth.tx_max_size_bytes.into(),
                    ),
                ];
                for (name, used, max) in limits {
                    if used > max {
                        run.violations.push(Violation {
                            rule: name,
                            detail: format!("{name} {used} exceeds the network limit {max}"),
                        });
                    }
                }
                if declared_fee > inv.declared.resource_fee {
                    run.violations.push(Violation {
                        rule: "minimum resource fee",
                        detail: format!(
                            "resource fee {} is below the network minimum {declared_fee}",
                            inv.declared.resource_fee
                        ),
                    });
                }

                let result = match outcome {
                    Ok(result) => result,
                    Err(err) => {
                        run.host_error = Some(format!("{:?}", err.error));
                        return Ok(run);
                    }
                };
                let value = match result.encoded_invoke_result {
                    Ok(value) => value,
                    Err(err) => {
                        run.host_error = Some(format!("{:?}", err.error));
                        return Ok(run);
                    }
                };
                run.host_success = true;

                for change in &result.ledger_changes {
                    if !change.read_only {
                        run.write_bytes += change
                            .encoded_new_value
                            .as_ref()
                            .map_or(0, |v| v.len() as u32);
                        run.writes
                            .insert(change.encoded_key.clone(), change.encoded_new_value.clone());
                    }
                }
                let events_size = result
                    .encoded_contract_events
                    .iter()
                    .map(|e| e.len() as u32)
                    .sum::<u32>()
                    .saturating_add(value.len() as u32);

                let rent_write = compute_rent_write_fee_per_1kb(
                    settings.average_state_size()?,
                    &RentWriteFeeConfiguration {
                        state_target_size_bytes: ledger_cost.soroban_state_target_size_bytes,
                        rent_fee_1kb_state_size_low: ledger_cost.rent_fee1_kb_soroban_state_size_low,
                        rent_fee_1kb_state_size_high: ledger_cost
                            .rent_fee1_kb_soroban_state_size_high,
                        state_size_rent_fee_growth_factor: ledger_cost
                            .soroban_state_rent_fee_growth_factor,
                    },
                );
                let rent = compute_rent_fee(
                    &extract_rent_changes(&result.ledger_changes),
                    &RentFeeConfiguration {
                        fee_per_write_1kb: fee_config.fee_per_write_1kb,
                        fee_per_rent_1kb: rent_write,
                        fee_per_write_entry: fee_config.fee_per_write_entry,
                        persistent_rent_rate_denominator: archival.persistent_rent_rate_denominator,
                        temporary_rent_rate_denominator: archival.temp_rent_rate_denominator,
                    },
                    inv.sequence,
                );
                let (non_refundable, events_fee) = compute_transaction_resource_fee(
                    &resources(
                        u32::try_from(run.cpu).unwrap_or(u32::MAX),
                        run.write_bytes,
                        events_size,
                    ),
                    &fee_config,
                );
                run.fee = Some(non_refundable.saturating_add(events_fee).saturating_add(rent));
                run.events = result.encoded_contract_events;
                run.return_value = Some(value);

                if run.write_bytes > inv.declared.write_bytes {
                    run.violations.push(Violation {
                        rule: "declared write bytes",
                        detail: format!(
                            "wrote {} bytes but declared {}",
                            run.write_bytes, inv.declared.write_bytes
                        ),
                    });
                }
                if events_size > events_cfg.tx_max_contract_events_size_bytes {
                    run.violations.push(Violation {
                        rule: "events size",
                        detail: format!(
                            "events and return value of {events_size} bytes exceed the network limit {}",
                            events_cfg.tx_max_contract_events_size_bytes
                        ),
                    });
                }
                let refundable = inv.declared.resource_fee.saturating_sub(declared_fee);
                let needed = rent.saturating_add(events_fee);
                if needed > refundable {
                    run.violations.push(Violation {
                        rule: "refundable fee",
                        detail: format!(
                            "insufficient refundable fee: needs {needed}, has {refundable}"
                        ),
                    });
                }
                Ok(run)
            }
        }
    };
}

pub(crate) use host_executor;
