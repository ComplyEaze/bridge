//! Thin MCP presentation of the classified currency read (bridge#551): the
//! company's Currency masters, as Tally sent them, with the base each read
//! identifies. No request is new: the read is the one `outstandings` already
//! sends, and `vouchers` and `trial_balance` send on a book with
//! foreign-currency entries or several masters; the base rule is
//! TALLY_PROTOCOL_REFERENCE §9.10a.2.
use super::*;
use crate::tally::runtime::with_read_evidence;

const VERIFICATION: &str = "stable_paired_sources_with_company_identity_and_extent_guards";

fn currency_json(currency: &bridge_tally_protocol::native_outstandings::ListedCurrency) -> Value {
    json!({
        "name": currency.name(),
        "mailing_name": currency.mailing_name(),
        "original_name": currency.original_name(),
        "decimal_places": currency.decimal_places(),
        "is_base": currency.is_base(),
    })
}

impl Server {
    pub(super) async fn currencies(&self, args: &Value) -> Result<ToolOutcome, ToolFailure> {
        let guid = required_string(args, "company_guid")?;
        let (company, identity, prior) = self.verified_company(guid).await?;
        let read = self
            .runtime
            .detect_classified_base_currency_with_extent(self.tally_config(), &identity)
            .await
            .map_err(|error| {
                ToolFailure::from_runtime("currencies_read_failed", error)
                    .with_prior_evidence(prior.clone())
            })?;
        // A master whose text Tally lost or that hides text refuses the whole
        // list, with a cause naming the field (`CurrencyMasters::listing`).
        let listing = read.listing().map_err(|error| {
            ToolFailure::from_runtime(
                "currencies_read_failed",
                with_read_evidence(anyhow::Error::new(error), read.evidence()),
            )
            .with_prior_evidence(prior.clone())
        })?;
        let several = listing.len() > 1;
        let evidence = combine_evidence(prior, evidence_from_runtime_read(read.evidence()));
        let payload = json!({
            "company": company_json(&company, std::slice::from_ref(&company)),
            "result": {
                "state": "observed",
                "basis": "tally_currency_collection_today",
                "currencies": listing.iter().map(currency_json).collect::<Vec<_>>(),
                "original_names_read": several,
                "verification": VERIFICATION,
                "limitations": [
                    "These are the Currency masters Tally holds today, in the order Tally sent them. They say nothing about which currencies the vouchers use",
                    "name is the master's own name, which Tally uses as its symbol; neither name nor mailing_name is an ISO code",
                    "original_name is read only when the company has more than one Currency master (original_names_read); with one master it is null because it was not asked for, not because it is blank",
                    "is_base marks the one master whose original_name equals the currency name in Tally's Company record; with one master that master is the base; when no master or more than one matches, none is marked",
                    "A name, mailing name or original name that holds a question mark or a replacement character (text Tally could not export) or a control, bidirectional or invisible character refuses the whole list, naming the field: a question mark is refused even where a master's own text holds one",
                    "Measured on captured answers of synthetic books on TallyPrime 7.1 Silver; other releases and Gold are not measured",
                    "Nothing this tool returns changes what another tool reads or refuses",
                ],
            },
        });
        Ok(ToolOutcome {
            payload,
            evidence,
            company_guid: Some(guid.to_string()),
            truncated: false,
        })
    }
}

#[cfg(test)]
#[path = "agent_currencies_tests.rs"]
mod tests;
