//! Network configuration settings (`ConfigSettingEntry`) and proposed changes to them.

use crate::error::{Error, Result};
use crate::source::HistorySource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use stellar_xdr::{
    ConfigSettingContractBandwidthV0, ConfigSettingContractComputeV0,
    ConfigSettingContractEventsV0, ConfigSettingContractHistoricalDataV0,
    ConfigSettingContractLedgerCostExtV0, ConfigSettingContractLedgerCostV0, ConfigSettingEntry,
    ConfigSettingId, ConfigUpgradeSet, ContractCostParams, LedgerEntryData, LedgerKey,
    LedgerKeyConfigSetting, Limits, ReadXdr, StateArchivalSettings,
};

const NEEDED: [ConfigSettingId; 10] = [
    ConfigSettingId::ContractComputeV0,
    ConfigSettingId::ContractLedgerCostV0,
    ConfigSettingId::ContractLedgerCostExtV0,
    ConfigSettingId::ContractHistoricalDataV0,
    ConfigSettingId::ContractEventsV0,
    ConfigSettingId::ContractBandwidthV0,
    ConfigSettingId::ContractCostParamsCpuInstructions,
    ConfigSettingId::ContractCostParamsMemoryBytes,
    ConfigSettingId::StateArchival,
    ConfigSettingId::LiveSorobanStateSizeWindow,
];

#[derive(Clone, Debug)]
pub struct NetworkSettings {
    entries: BTreeMap<ConfigSettingId, ConfigSettingEntry>,
}

/// A proposed settings change applied to the target side of a replay.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsOverride {
    /// Shown in reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Base64 `ConfigUpgradeSet` XDR, as validators vote on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_upgrade_set: Option<String>,
    /// `ConfigSettingEntry` values in stellar-xdr JSON form; each replaces the whole setting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<ConfigSettingEntry>,
    /// Scales every CPU cost model term, e.g. 120 makes everything 20% dearer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_cost_percent: Option<u32>,
    /// Scales every memory cost model term.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_cost_percent: Option<u32>,
}

impl SettingsOverride {
    /// True when applying it would change nothing.
    pub fn is_empty(&self) -> bool {
        self.config_upgrade_set.is_none()
            && self.entries.is_empty()
            && self.cpu_cost_percent.is_none()
            && self.mem_cost_percent.is_none()
    }
}

macro_rules! setting {
    ($name:ident, $variant:ident, $ty:ty) => {
        pub fn $name(&self) -> Result<&$ty> {
            match self.entries.get(&ConfigSettingId::$variant) {
                Some(ConfigSettingEntry::$variant(value)) => Ok(value),
                _ => Err(Error::Settings(format!(
                    "missing setting {}",
                    stringify!($variant)
                ))),
            }
        }
    };
}

impl NetworkSettings {
    pub fn from_entries(entries: impl IntoIterator<Item = ConfigSettingEntry>) -> Self {
        Self {
            entries: entries.into_iter().map(|e| (e.discriminant(), e)).collect(),
        }
    }

    /// Keys of the settings a replay needs.
    pub fn keys() -> Vec<LedgerKey> {
        NEEDED
            .iter()
            .map(|id| {
                LedgerKey::ConfigSetting(LedgerKeyConfigSetting {
                    config_setting_id: *id,
                })
            })
            .collect()
    }

    /// Loads the settings in force now. RPC does not serve historical settings.
    pub fn load(source: &dyn HistorySource) -> Result<Self> {
        let stored = source.current_entries(&Self::keys())?;
        let settings = Self::from_entries(stored.into_iter().filter_map(|s| match s.entry.data {
            LedgerEntryData::ConfigSetting(setting) => Some(setting),
            _ => None,
        }));
        if let Some(missing) = NEEDED.iter().find(|id| !settings.entries.contains_key(id)) {
            return Err(Error::Settings(format!(
                "the source did not return {}",
                missing.name()
            )));
        }
        Ok(settings)
    }

    pub fn entries(&self) -> impl Iterator<Item = &ConfigSettingEntry> {
        self.entries.values()
    }

    pub fn with_override(&self, change: &SettingsOverride) -> Result<Self> {
        let mut next = self.clone();
        if let Some(xdr) = &change.config_upgrade_set {
            let set = ConfigUpgradeSet::from_xdr_base64(xdr.trim(), Limits::none())?;
            for entry in set.updated_entry.iter() {
                next.entries.insert(entry.discriminant(), entry.clone());
            }
        }
        for entry in &change.entries {
            next.entries.insert(entry.discriminant(), entry.clone());
        }
        if let Some(percent) = change.cpu_cost_percent {
            next.scale(ConfigSettingId::ContractCostParamsCpuInstructions, percent)?;
        }
        if let Some(percent) = change.mem_cost_percent {
            next.scale(ConfigSettingId::ContractCostParamsMemoryBytes, percent)?;
        }
        Ok(next)
    }

    fn scale(&mut self, id: ConfigSettingId, percent: u32) -> Result<()> {
        let params = match self.entries.get_mut(&id) {
            Some(
                ConfigSettingEntry::ContractCostParamsCpuInstructions(params)
                | ConfigSettingEntry::ContractCostParamsMemoryBytes(params),
            ) => params,
            _ => return Err(Error::Settings(format!("missing setting {}", id.name()))),
        };
        let scale = |v: i64| v.saturating_mul(i64::from(percent)) / 100;
        let scaled: Vec<_> = params
            .0
            .iter()
            .cloned()
            .map(|mut p| {
                p.const_term = scale(p.const_term);
                p.linear_term = scale(p.linear_term);
                p
            })
            .collect();
        params.0 = scaled.try_into()?;
        Ok(())
    }

    setting!(compute, ContractComputeV0, ConfigSettingContractComputeV0);
    setting!(
        ledger_cost,
        ContractLedgerCostV0,
        ConfigSettingContractLedgerCostV0
    );
    setting!(
        ledger_cost_ext,
        ContractLedgerCostExtV0,
        ConfigSettingContractLedgerCostExtV0
    );
    setting!(
        historical,
        ContractHistoricalDataV0,
        ConfigSettingContractHistoricalDataV0
    );
    setting!(events, ContractEventsV0, ConfigSettingContractEventsV0);
    setting!(
        bandwidth,
        ContractBandwidthV0,
        ConfigSettingContractBandwidthV0
    );
    setting!(
        cpu_params,
        ContractCostParamsCpuInstructions,
        ContractCostParams
    );
    setting!(
        mem_params,
        ContractCostParamsMemoryBytes,
        ContractCostParams
    );
    setting!(archival, StateArchival, StateArchivalSettings);

    /// Average live Soroban state size, which drives the rent write fee.
    pub fn average_state_size(&self) -> Result<i64> {
        match self
            .entries
            .get(&ConfigSettingId::LiveSorobanStateSizeWindow)
        {
            Some(ConfigSettingEntry::LiveSorobanStateSizeWindow(window)) if !window.is_empty() => {
                let total: u128 = window.iter().map(|v| u128::from(*v)).sum();
                Ok((total / window.len() as u128).min(i64::MAX as u128) as i64)
            }
            _ => Err(Error::Settings("missing the state size window".into())),
        }
    }
}
