//! The three small reads an invoice build adds, and how their answers are read.
//!
//! Each answer is parsed at the edge into a value that cannot be wrong later:
//! a voucher type with its series-level numbering, a ledger's bill-wise flag,
//! the company's GST registration. Nothing here guesses: a missing element, a repeated
//! one, or a name two rows claim is an error, never a default.
//!
//! What each read was observed to return (TallyPrime 7.1 Silver, 6 Oct 2026,
//! one real book; its answers are held privately and are not
//! in this repository): the voucher-type collection with no field
//! list returns every type, with the
//! type's reserved name as an attribute, its PARENT, its GUID, a top-level
//! NUMBERINGMETHOD and, inside `VOUCHERNUMBERSERIES.LIST`, the series-level
//! one that decides what an import's supplied number does. A `Ledger` row
//! returns `ISBILLWISEON` as Yes or No. The tax-unit collection was read on
//! BRIDGE PILOT LAB (TallyPrime 7.1 Silver, 9 Oct 2026) with the code's own
//! request, and once more with a hand-typed one: the Default Tax Unit and one
//! GST registration, each GUID the company's GUID with a suffix, the
//! registration's dated rows under `GSTREGISTRATIONDETAILS.LIST`.

use super::super::super::voucher_type_class::ReservedVoucherClass;
use super::super::verification::folded_number;
use super::super::InvoiceClass;
use super::InvoiceNumber;
use crate::agent::failure_code::InvoiceCompanyRegistrationCode;
use crate::agent::failure_code::InvoiceReadCode;
use crate::agent::failure_code::InvoiceVoucherTypeCode;
use bridge_tally_core::TallyDate;
use bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName;
use quick_xml::events::Event;
use std::collections::BTreeMap;

/// One element of a collection answer: its attributes and the text of every
/// descendant, keyed by the path from the row ("PARENT",
/// "VOUCHERNUMBERSERIES.LIST/NUMBERINGMETHOD"). A key can repeat.
#[derive(Debug, Default)]
pub(super) struct Row {
    pub(super) attributes: BTreeMap<String, String>,
    pub(super) fields: Vec<(String, String)>,
    /// Each direct child whose tag ends in `.LIST`, as its own row (its fields
    /// are relative to it): the ledger entries of a voucher.
    pub(super) lists: Vec<(String, Row)>,
    /// The path of each element that came back with no text (`<GSTHSNNAME/>`):
    /// present, unlike an element that did not come back.
    pub(super) empties: Vec<String>,
}

impl Row {
    /// The one value at `path`, `Ok(None)` when absent or empty, an error when repeated.
    pub(super) fn one(&self, path: &str) -> Result<Option<&str>, InvoiceReadCode> {
        let mut found = self.fields.iter().filter(|(key, _)| key == path);
        let first = found.next().map(|(_, value)| value.as_str());
        let occurrences = usize::from(first.is_some())
            + found.count()
            + self.empties.iter().filter(|key| *key == path).count();
        if occurrences > 1 {
            return Err(InvoiceReadCode::FieldRepeated);
        }
        Ok(first)
    }

    pub(super) fn all<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.fields
            .iter()
            .filter(move |(key, _)| key == path)
            .map(|(_, value)| value.as_str())
    }

    /// The one element at `path` of a list's row, told apart as absent, empty
    /// or text (cleaned as `clean` does); an error when repeated.
    pub(super) fn entry_text(&self, path: &str) -> Result<EntryText, InvoiceReadCode> {
        let empty = self.empties.iter().filter(|key| *key == path).count();
        match (self.one(path)?, empty) {
            (None, 0) => Ok(EntryText::Absent),
            (None, 1) => Ok(EntryText::Empty),
            (Some(text), 0) => Ok(match clean(text) {
                cleaned if cleaned.is_empty() => EntryText::Empty,
                cleaned => EntryText::Text(cleaned),
            }),
            _ => Err(InvoiceReadCode::FieldRepeated),
        }
    }
}

fn entity(name: &str) -> Option<String> {
    Some(
        match name {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            _ => {
                let digits = name.strip_prefix('#')?;
                let code = match digits.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => digits.parse().ok()?,
                };
                return char::from_u32(code).map(String::from);
            }
        }
        .to_string(),
    )
}

/// The rows named `row_tag`, each with the text of its descendants. Tally's
/// numeric references to control characters (`&#4;`) are not legal XML, so
/// they are marked first exactly as the other parsers in this crate do.
pub(super) fn rows(xml: &str, row_tag: &str) -> Result<Vec<Row>, InvoiceReadCode> {
    let xml = bridge_tally_protocol::mark_forbidden_numeric_references(xml);
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut path: Vec<String> = Vec::new();
    let mut row_depth: Option<usize> = None;
    let mut list_depth: Option<usize> = None;
    let mut sub = Row::default();
    let mut current = Row::default();
    let mut out = Vec::new();
    let mut text = String::new();
    let mut status: Option<String> = None;
    let mut collection = false;
    // Whether the element being closed has had no child element: a leaf.
    let mut leaf = false;
    loop {
        match reader
            .read_event()
            .map_err(|_| InvoiceReadCode::Malformed)?
        {
            Event::Start(start) => {
                let name = start.name().as_ref().to_string();
                text.clear();
                leaf = true;
                collection |= name == "COLLECTION";
                // Only a direct child of the COLLECTION is a row: the answer's
                // CMPINFO block carries counters named like the rows
                // (`<VOUCHERTYPE>0</VOUCHERTYPE>`), which are not rows.
                if row_depth.is_none()
                    && name == row_tag
                    && path.last().map(String::as_str) == Some("COLLECTION")
                {
                    row_depth = Some(path.len());
                    current = Row::default();
                    for attribute in start.attributes().with_checks(true) {
                        let attribute = attribute.map_err(|_| InvoiceReadCode::Malformed)?;
                        let key = attribute.key.as_ref().to_string();
                        let value = attribute
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| InvoiceReadCode::Malformed)?;
                        current.attributes.insert(key, value.into_owned());
                    }
                }
                if let Some(depth) = row_depth {
                    if list_depth.is_none() && path.len() == depth + 1 && name.ends_with(".LIST") {
                        list_depth = Some(path.len());
                        sub = Row::default();
                    }
                }
                path.push(name);
            }
            Event::Text(chunk) => {
                text.push_str(&chunk);
            }
            Event::GeneralRef(reference) => {
                let name: &str = &reference;
                text.push_str(&entity(name).ok_or(InvoiceReadCode::Malformed)?);
            }
            Event::End(_) => {
                let Some(name) = path.pop() else {
                    return Err(InvoiceReadCode::Malformed);
                };
                if name == "STATUS"
                    && path.as_slice() == ["ENVELOPE", "HEADER"]
                    && status.replace(text.trim().to_string()).is_some()
                {
                    return Err(InvoiceReadCode::StatusRepeated);
                }
                if let Some(depth) = row_depth {
                    if path.len() == depth && name == row_tag {
                        out.push(std::mem::take(&mut current));
                        row_depth = None;
                    } else if list_depth == Some(path.len()) && name.ends_with(".LIST") {
                        current.lists.push((name, std::mem::take(&mut sub)));
                        list_depth = None;
                    } else if path.len() > depth {
                        if let Some(list) = list_depth {
                            let inner = path[list + 1..]
                                .iter()
                                .cloned()
                                .chain(std::iter::once(name.clone()))
                                .collect::<Vec<_>>()
                                .join("/");
                            let value = text.trim();
                            if !value.is_empty() {
                                sub.fields.push((inner, value.to_string()));
                            } else if leaf {
                                sub.empties.push(inner);
                            }
                        }
                        // A leaf: record its text under the path below the row.
                        let relative = path[depth + 1..]
                            .iter()
                            .cloned()
                            .chain(std::iter::once(name))
                            .collect::<Vec<_>>()
                            .join("/");
                        let value = text.trim();
                        if !value.is_empty() {
                            current.fields.push((relative, value.to_string()));
                        } else if leaf && list_depth.is_none() {
                            current.empties.push(relative);
                        }
                    }
                }
                text.clear();
                leaf = false;
            }
            Event::Empty(empty) => {
                collection |= empty.name().as_ref() == "COLLECTION";
                leaf = false;
                if let (Some(_), Some(list)) = (row_depth, list_depth) {
                    sub.empties.push(
                        path[list + 1..]
                            .iter()
                            .cloned()
                            .chain(std::iter::once(empty.name().as_ref().to_string()))
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                } else if let Some(depth) = row_depth {
                    current.empties.push(
                        path[depth + 1..]
                            .iter()
                            .cloned()
                            .chain(std::iter::once(empty.name().as_ref().to_string()))
                            .collect::<Vec<_>>()
                            .join("/"),
                    );
                }
                // A row written as an empty element is still a row, with no
                // fields and no attributes: its reader refuses it or reports
                // every field as different, and never counts it as "no rows".
                if row_depth.is_none()
                    && empty.name().as_ref() == row_tag
                    && path.last().map(String::as_str) == Some("COLLECTION")
                {
                    out.push(Row::default());
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !path.is_empty() {
        return Err(InvoiceReadCode::Malformed);
    }
    // An empty answer must be Tally's success, never its error text read as
    // "no rows".
    if status.as_deref() != Some("1") {
        return Err(InvoiceReadCode::StatusNotSuccess);
    }
    // "No rows" is an answer only from a collection that came back: a success
    // envelope without one is some other shape, never an empty collection.
    if !collection {
        return Err(InvoiceReadCode::CollectionAbsent);
    }
    Ok(out)
}

/// A voucher type as the book defines it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VoucherTypeRow {
    pub(super) name: String,
    pub(super) guid: String,
    /// Tally's reserved name: set on a predefined type, empty on a user's.
    pub(super) reserved_name: String,
    pub(super) parent: String,
    /// Each number series of the type, with its numbering method and its
    /// "prevent duplicates" flag (`None` when the answer gave none).
    pub(super) series: Vec<(String, String, Option<String>)>,
}

/// What a named voucher type resolves to for an invoice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResolvedVoucherType {
    pub(super) guid: String,
    /// The reserved class its parent chain reaches ("Sales").
    pub(super) class: String,
}

pub(in crate::agent) fn render_voucher_types_request(company: &ValidatedCompanyName) -> String {
    let static_variables =
        company.xml_static_variables("<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>", "");
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Invoice Voucher Types</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><COLLECTION NAME=\"Bridge Invoice Voucher Types\" ISMODIFY=\"No\"><TYPE>VoucherType</TYPE><NATIVEMETHOD>*</NATIVEMETHOD></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

pub(super) fn parse_voucher_types(xml: &str) -> Result<Vec<VoucherTypeRow>, InvoiceReadCode> {
    let mut types = Vec::new();
    for row in rows(xml, "VOUCHERTYPE")? {
        let name = row
            .attributes
            .get("NAME")
            .cloned()
            .ok_or(InvoiceReadCode::VoucherTypeRowUnnamed)?;
        let guid = row
            .one("GUID")?
            .ok_or(InvoiceReadCode::VoucherTypeRowWithoutGuid)?
            .to_string();
        let parent = row.one("PARENT")?.unwrap_or_default().to_string();
        let reserved_name = row
            .attributes
            .get("RESERVEDNAME")
            .cloned()
            .unwrap_or_default();
        let methods = row
            .all("VOUCHERNUMBERSERIES.LIST/NUMBERINGMETHOD")
            .collect::<Vec<_>>();
        let names = row.all("VOUCHERNUMBERSERIES.LIST/NAME").collect::<Vec<_>>();
        // The flag is aligned to its series only when every series has one;
        // none at all reads as unknown, and some but not all is unreadable.
        let guards = row
            .all("VOUCHERNUMBERSERIES.LIST/PREVENTDUPLICATES")
            .map(|flag| Some(flag.to_string()))
            .collect::<Vec<_>>();
        let guards = match guards.len() {
            0 => vec![None; names.len()],
            n if n == names.len() => guards,
            _ => return Err(InvoiceReadCode::VoucherTypeSeriesUnreadable),
        };
        if methods.len() != names.len() {
            return Err(InvoiceReadCode::VoucherTypeSeriesUnreadable);
        }
        let series = names
            .into_iter()
            .zip(methods)
            .zip(guards)
            .map(|((name, method), guard)| (name.to_string(), method.to_string(), guard))
            .collect();
        types.push(VoucherTypeRow {
            name,
            guid,
            reserved_name,
            parent,
            series,
        });
    }
    Ok(types)
}

/// The type the caller named, its class by the parent chain, and whether a
/// supplied voucher number survives on it. Every doubt is a refusal.
pub(super) fn resolve_voucher_type(
    types: &[VoucherTypeRow],
    name: &str,
    class: ReservedVoucherClass,
) -> Result<ResolvedVoucherType, InvoiceVoucherTypeCode> {
    let named = types
        .iter()
        .filter(|row| row.name == name)
        .collect::<Vec<_>>();
    let target = match named.as_slice() {
        [] => return Err(InvoiceVoucherTypeCode::NotFound),
        [one] => *one,
        _ => return Err(InvoiceVoucherTypeCode::NameAmbiguous),
    };
    // Walk to a predefined type; a type whose parent is itself is the root.
    let mut at = target;
    let mut hops = 0;
    let reached = loop {
        if !at.reserved_name.is_empty() {
            break at.reserved_name.as_str();
        }
        hops += 1;
        if hops > types.len() {
            return Err(InvoiceVoucherTypeCode::ChainCycles);
        }
        let parents = types
            .iter()
            .filter(|row| row.name == at.parent)
            .collect::<Vec<_>>();
        at = match parents.as_slice() {
            [one] => one,
            [] => return Err(InvoiceVoucherTypeCode::ParentMissing),
            _ => return Err(InvoiceVoucherTypeCode::ParentAmbiguous),
        };
    };
    if reached != class.name() {
        return Err(InvoiceVoucherTypeCode::WrongClass);
    }
    // The GUID goes into the read-back's formula: checked here, at the build,
    // so a post never finds it unusable after the voucher is in the book.
    if VoucherTypeGuid::parse(&target.guid).is_none() {
        return Err(InvoiceVoucherTypeCode::GuidUnusable);
    }
    // The series-level method decides what an import's supplied number does,
    // not the top-level field (measured, §9.16: one book's predefined Sales
    // type reads Automatic (Manual Override) on top and Manual in its series;
    // the type keyed for the rehearsal reads None on top and Manual in its
    // series).
    // Its "prevent duplicates" flag is the guard the number read's control
    // relies on when no invoice of the company stands as sent (its first, or
    // every one after a person's release). On two Sales types with one Manual
    // series, in two sittings on one book, it declined a number already in the
    // book in the import's answer, with no dialog (PARTIAL: row S4, §9.16, the
    // bullet on two invoices that differ only by their number; row 2162-KD,
    // ADR 0004's amendment of 2026-11-09, item 12); §9.8 measured it on Journal
    // and Payment vouchers before.
    match target.series.as_slice() {
        [(_, method, Some(guard))] if method == "Manual" && guard == "Yes" => {}
        [(_, method, _)] if method == "Manual" => {
            return Err(InvoiceVoucherTypeCode::DuplicatesAllowed)
        }
        [] => return Err(InvoiceVoucherTypeCode::SeriesMissing),
        [_] => return Err(InvoiceVoucherTypeCode::NumberingNotManual),
        _ => return Err(InvoiceVoucherTypeCode::SeveralSeries),
    }
    Ok(ResolvedVoucherType {
        guid: target.guid.clone(),
        class: reached.to_string(),
    })
}

/// A voucher type's GUID as the read-back puts it inside a TDL string literal.
/// Its alphabet is closed (hex and hyphen, at most 64 characters), unlike a
/// ledger's name, so nothing a ledger is called can alter the formula. Parsed
/// once; the read-back takes only this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::agent) struct VoucherTypeGuid(String);

impl VoucherTypeGuid {
    pub(in crate::agent) fn parse(guid: &str) -> Option<Self> {
        let admitted = !guid.is_empty()
            && guid.len() <= 64
            && guid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        admitted.then(|| Self(guid.to_string()))
    }

    pub(in crate::agent) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The vouchers of the financial year that carry this number, whatever their
/// type, each with the measured per-row class compute (`$$IsSales` of the row's
/// voucher type, bridge#625). GST requires an invoice number to be unique within
/// the year across every series, and a book can hold several Sales types, so the
/// class is decided here, in the program, from that compute. Only measured
/// primitives reach Tally: a date formula on literal dates (SVFROMDATE and
/// SVTODATE do not limit a collection), a voucher-number equality (the form the
/// hand-keyed invoice read used) and the class compute. The e-invoice details
/// say whether a voucher holding the number carries an IRN: with them the lab's
/// answers were the answers without them plus the three elements on each row
/// (#2162 item 8, `lab/2162-irn-read-answers` R1, protocol reference §8.2j).
// Retired from the build by the month reads below (#2162 item 11); kept for
// the tests that pin the request the one-number captures answered.
#[cfg(test)]
pub(in crate::agent) fn render_invoice_number_request(
    company: &ValidatedCompanyName,
    number: &InvoiceNumber,
    (from, to): (&TallyDate, &TallyDate),
) -> String {
    let (number, from, to) = (number.as_str(), from.as_str(), to.as_str());
    // The one-number captures this request is pinned to were Sales.
    let compute = class_compute(InvoiceClass::Sales);
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            "<SVFROMDATE TYPE=\"Date\">{from}</SVFROMDATE><SVTODATE TYPE=\"Date\">{to}</SVTODATE>"
        ),
    );
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Invoice Number</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE=\"Formulae\" NAME=\"BridgeInvoiceNumber\">$Date &gt;= $$Date:\"{from}\" AND $Date &lt;= $$Date:\"{to}\" AND $VoucherNumber = \"{number}\"</SYSTEM><COLLECTION NAME=\"Bridge Invoice Number\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>DATE, VOUCHERNUMBER, VOUCHERTYPENAME, ISCANCELLED, IRN, IRNACKNO, IRNACKDATE</FETCH>{compute}<FILTERS>BridgeInvoiceNumber</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

/// Every voucher of one window, whatever its type and number, with the same
/// fetch list and class compute as the number read: the number read less its
/// number term. Tally cannot be asked whether two numbers match after case and
/// leading zeros are ignored (row 2162-S4: its own filter and duplicate guard
/// ignore case but not a dropped zero), so the program compares the window's
/// numbers itself. One read of the year does not fit the transport on a dense
/// book (row 2162-S6: 83.7 MB, 44 s), so the year is read a calendar month at
/// a time (row 2162-S7: every dense month under 15 s and 24 MiB, the months'
/// rows equal to the year's). The lab sent this request for each month of a
/// year and for a whole year (`lab/2162-s7-sheet` at b63accd9).
pub(in crate::agent) fn render_invoice_window_numbers_request(
    company: &ValidatedCompanyName,
    class: InvoiceClass,
    (from, to): (&TallyDate, &TallyDate),
) -> String {
    let (from, to) = (from.as_str(), to.as_str());
    let compute = class_compute(class);
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            "<SVFROMDATE TYPE=\"Date\">{from}</SVFROMDATE><SVTODATE TYPE=\"Date\">{to}</SVTODATE>"
        ),
    );
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Invoice Number</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE=\"Formulae\" NAME=\"BridgeInvoiceNumber\">$Date &gt;= $$Date:\"{from}\" AND $Date &lt;= $$Date:\"{to}\"</SYSTEM><COLLECTION NAME=\"Bridge Invoice Number\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>DATE, VOUCHERNUMBER, VOUCHERTYPENAME, ISCANCELLED, IRN, IRNACKNO, IRNACKDATE</FETCH>{compute}<FILTERS>BridgeInvoiceNumber</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

/// The calendar months from `from` to `to`, each as its first and last day,
/// or `None` unless `from` is a first of the month and `to` the last day of a
/// month on or after it. The financial year's window is such a span.
pub(in crate::agent) fn calendar_months(
    from: &TallyDate,
    to: &TallyDate,
) -> Option<Vec<(TallyDate, TallyDate)>> {
    if from > to || !from.as_str().ends_with("01") || to.next_day().ok()?.as_str().get(6..)? != "01"
    {
        return None;
    }
    let mut months = Vec::new();
    let mut first = from.clone();
    while first <= *to {
        let (year, month): (u32, u32) = (
            first.as_str().get(..4)?.parse().ok()?,
            first.as_str().get(4..6)?.parse().ok()?,
        );
        let next = if month == 12 {
            format!("{:04}0101", year + 1)
        } else {
            format!("{year:04}{:02}01", month + 1)
        };
        let next = TallyDate::parse(next).ok()?;
        months.push((first, next.previous_day().ok()?));
        first = next;
    }
    Some(months)
}

/// The number reads' per-row class compute: the class's `$$Is<Class>` of the
/// row's voucher type, answered in the element the voucher reads already use
/// for that class (bridge#625, §8.2e). For Sales it is
/// `BRIDGEVCHISSALES:$$IsSales:$VoucherTypeName`.
fn class_compute(class: InvoiceClass) -> String {
    let class = class.reserved();
    format!(
        "<COMPUTE>{}:{}:$VoucherTypeName</COMPUTE>",
        class.tag(),
        class.function()
    )
}

/// The returned vouchers of the invoice's class. A row whose class element is
/// missing or is neither Yes nor No is an error: an unknown function omits its
/// element, so a gap is never a No.
fn class_rows(xml: &str, class: InvoiceClass) -> Result<Vec<Row>, InvoiceReadCode> {
    let mut sales = Vec::new();
    for row in rows(xml, "VOUCHER")? {
        match row.one(class.reserved().tag())? {
            Some("Yes") => sales.push(row),
            Some("No") => {}
            _ => return Err(InvoiceReadCode::NumberClassUnread),
        }
    }
    Ok(sales)
}

/// The GUID of each voucher of `class` a window read of the invoice's number
/// returned, cancelled ones included: the control of a Purchase's supplier-bill
/// read of the same month (#628), which must return each of them. A row of
/// the class with no GUID is an error, never a voucher left out of the control.
pub(super) fn class_guids(xml: &str, class: InvoiceClass) -> Result<Vec<String>, InvoiceReadCode> {
    class_rows(xml, class)?
        .iter()
        .map(|row| {
            row.one("GUID")?
                .map(str::trim)
                .filter(|guid| !guid.is_empty())
                .map(str::to_string)
                .ok_or(InvoiceReadCode::NumberRowGuidMissing)
        })
        .collect()
}

/// Every voucher a window read of the invoice's number returned, by its
/// lower-case GUID, with whether its class compute answered `class`: how a
/// Purchase's supplier-ledger read of the same month, which carries no class
/// computes, is classed (#628). A row with no GUID, a GUID twice or a class
/// not answered is an error, never a voucher of another class.
pub(super) fn guid_classes(
    xml: &str,
    class: InvoiceClass,
) -> Result<std::collections::BTreeMap<String, bool>, InvoiceReadCode> {
    let mut classes = std::collections::BTreeMap::new();
    for row in rows(xml, "VOUCHER")? {
        let of_class = match row.one(class.reserved().tag())? {
            Some("Yes") => true,
            Some("No") => false,
            _ => return Err(InvoiceReadCode::NumberClassUnread),
        };
        let guid = row
            .one("GUID")?
            .map(str::trim)
            .filter(|guid| !guid.is_empty())
            .ok_or(InvoiceReadCode::NumberRowGuidMissing)?
            .to_lowercase();
        if classes.insert(guid, of_class).is_some() {
            return Err(InvoiceReadCode::NumberRowGuidRepeated);
        }
    }
    Ok(classes)
}

/// What a window answer that did not show the control holds instead (#2162
/// item 13): its Sales-class row count, and the row of either class carrying
/// the control's voucher GUID, if one does, as that row reads. `None` for the
/// GUID when the journal recorded none for the control. The window read's
/// answer carries each voucher's `GUID` though its fetch list does not name it
/// (the captured `pilot-lab-number-*` answers), so a GUID seen under another
/// number, date or type tells a miss of one voucher from a read missing rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ControlMiss {
    pub(super) sales_rows: usize,
    pub(super) guid: Option<GuidSeen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GuidSeen {
    NotSeen,
    Seen {
        number: Option<String>,
        date: Option<String>,
        voucher_type: Option<String>,
    },
}

pub(super) fn control_miss(
    xml: &str,
    class: InvoiceClass,
    guid: Option<&str>,
) -> Result<ControlMiss, InvoiceReadCode> {
    let sales_rows = class_rows(xml, class)?.len();
    let guid = match guid {
        None => None,
        Some(guid) => {
            let mut seen = GuidSeen::NotSeen;
            for row in rows(xml, "VOUCHER")? {
                if row
                    .one("GUID")?
                    .is_some_and(|held| held.eq_ignore_ascii_case(guid))
                {
                    seen = GuidSeen::Seen {
                        number: row.one("VOUCHERNUMBER")?.map(str::to_string),
                        date: row.one("DATE")?.map(str::to_string),
                        voucher_type: row.one("VOUCHERTYPENAME")?.map(str::to_string),
                    };
                }
            }
            Some(seen)
        }
    };
    Ok(ControlMiss { sales_rows, guid })
}

/// A window read's verdict on one invoice number: whether a row of the invoice's
/// class in the window holds a number that folds to it (case and the leading zeros of
/// each digit run ignored, `folded_number`), and if so whether one such holder
/// carries an IRN. The window read returns every voucher of its window, so the
/// program, not Tally's filter, makes the comparison (row 2162-S4: Tally's
/// filter misses a dropped zero). A row of either class with no number holds
/// none. A row whose class cannot be read is an error, as for the number read.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NumberHolding {
    Unheld,
    Held { with_irn: bool },
}

pub(super) fn number_holding(
    xml: &str,
    class: InvoiceClass,
    number: &str,
) -> Result<NumberHolding, InvoiceReadCode> {
    let wanted = folded_number(number);
    let mut holding = NumberHolding::Unheld;
    for row in class_rows(xml, class)? {
        let held = row.one("VOUCHERNUMBER")?.and_then(folded_number);
        if wanted.is_some() && held == wanted {
            let with_irn = row.one("IRN")?.is_some();
            holding = match holding {
                NumberHolding::Held { with_irn: true } => holding,
                _ => NumberHolding::Held { with_irn },
            };
        }
    }
    Ok(holding)
}

/// The number's month reads sent again after a post (#2162): the posted
/// invoice, found by the read-back in `posted_type`, must be the only
/// voucher of the invoice's class in its financial year whose number folds to its own,
/// compared as the build compares it (`number_holding`). The read-back filters
/// on the posted type's GUID, so a Sales voucher of another type holding the
/// number is seen only here. `months` are the answers of every month of the
/// year, which the caller sends only when each came back. The difference names
/// each other type that holds the number, as Tally answered it; there is none
/// when exactly one such row came back in the whole year, in the posted type.
/// A month or row that cannot be read is a difference, never a pass (P3).
pub(super) fn number_after_post_difference(
    months: &[String],
    class: InvoiceClass,
    number: &str,
    posted_type: Option<&str>,
) -> Option<String> {
    use crate::agent::failure_code::InvoiceNumberAfterPostCode as Code;
    let code = |code: Code| Some(code.as_str().to_owned());
    let wanted = folded_number(number);
    let mut holders = Vec::new();
    for xml in months {
        let sales = match class_rows(xml, class) {
            Ok(sales) => sales,
            Err(unread) => return Some(unread.as_str().to_owned()),
        };
        for row in sales {
            match row.one("VOUCHERNUMBER") {
                Ok(held) if wanted.is_some() && held.and_then(folded_number) == wanted => {
                    holders.push(row);
                }
                Ok(_) => {}
                Err(unread) => return Some(unread.as_str().to_owned()),
            }
        }
    }
    let Some(posted_type) = posted_type else {
        return code(Code::TypeUnread);
    };
    let mut types = Vec::with_capacity(holders.len());
    for row in &holders {
        match row.one("VOUCHERTYPENAME") {
            Ok(Some(name)) => types.push(name),
            Ok(None) => return code(Code::TypeUnread),
            Err(unread) => return Some(unread.as_str().to_owned()),
        }
    }
    let others: std::collections::BTreeSet<&str> = types
        .iter()
        .copied()
        .filter(|name| *name != posted_type)
        .collect();
    if !others.is_empty() {
        let named: Vec<&str> = others.into_iter().collect();
        return Some(format!(
            "{}: {}",
            Code::InAnotherType.as_str(),
            named.join(", ")
        ));
    }
    match types.len() {
        1 => None,
        0 => code(Code::ReadMissedInvoice),
        _ => code(Code::NotUnique),
    }
}

/// Whether the number read for a known invoice (the control) found it: a row
/// carrying exactly that number and that date, read as the invoice's class. Any other
/// row is not the control, and a row whose class cannot be read is an error,
/// as for the read it controls.
pub(super) fn control_row_found(
    xml: &str,
    class: InvoiceClass,
    number: &str,
    date: &str,
) -> Result<bool, InvoiceReadCode> {
    Ok(!rows_carrying(xml, class, number, date)?.is_empty())
}

/// The rows of `class` carrying exactly `number` and `date`, as Tally wrote
/// them (no folding: the control and a note's original are named as the book
/// holds them). A row whose class cannot be read is an error.
fn rows_carrying(
    xml: &str,
    class: InvoiceClass,
    number: &str,
    date: &str,
) -> Result<Vec<Row>, InvoiceReadCode> {
    let mut carrying = Vec::new();
    for row in class_rows(xml, class)? {
        if row.one("VOUCHERNUMBER")? == Some(number) && row.one("DATE")? == Some(date) {
            carrying.push(row);
        }
    }
    Ok(carrying)
}

/// What the month read of a note's original invoice says of it (#2346,
/// question 3b of the design): no Sales-class row with its number and date,
/// only cancelled ones, or a live one.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum OriginalInvoiceRow {
    Absent,
    Cancelled,
    Live,
}

/// The original invoice's row in a Sales-class month read (the request row
/// 2162-M1 sent, unchanged), by its exact number and date. A live row wins over
/// a cancelled one of the same number and date. Every matching row's
/// `ISCANCELLED` must read Yes or No: a missing or other value is an error,
/// never taken for live or cancelled (P3).
pub(super) fn original_invoice_row(
    xml: &str,
    number: &str,
    date: &str,
) -> Result<OriginalInvoiceRow, InvoiceReadCode> {
    let mut found = OriginalInvoiceRow::Absent;
    for row in rows_carrying(xml, InvoiceClass::Sales, number, date)? {
        match row.one("ISCANCELLED")? {
            Some("No") => found = OriginalInvoiceRow::Live,
            Some("Yes") if found == OriginalInvoiceRow::Absent => {
                found = OriginalInvoiceRow::Cancelled;
            }
            Some("Yes") => {}
            _ => return Err(InvoiceReadCode::Malformed),
        }
    }
    Ok(found)
}

/// What a posted invoice reads back as: the voucher-level fields and every
/// ledger entry with its bill allocations. The fetch is the entry wildcard the
/// agent's voucher reads use (it returns the legs of an invoice-view voucher
/// as ALLLEDGERENTRIES.LIST, measured on a committed Sales capture) plus the GST
/// header fields. Measured together on the two invoices the rehearsal posted
/// (7 Oct 2026, §9.16): every field below came back. The four GSTR-1 status
/// fields were added on 10 Oct 2026 and `ISPOSTDATED` after them on 3 Nov 2026,
/// each time when the lab answered this request byte for byte (§9.16; the
/// `pilot-lab-invoice-readback-post-dated` fixtures). `GSTREGISTRATION` and
/// `CMPGSTIN` came last, on 10 Nov 2026, when the lab answered this request for
/// `BP/26-27/0010` with the two names Tally's own read of that voucher holds,
/// and nothing else in the answer moved (§9.16, "The company registration in the
/// read-back"; that answer holds a GSTIN, so it is not committed). The fetched
/// `GSTREGISTRATION` carries `TYPE="String"`, which `rows` does not keep, as
/// it keeps no attribute of any fetched field.
pub(in crate::agent) fn render_invoice_readback_request(
    company: &ValidatedCompanyName,
    type_guid: &VoucherTypeGuid,
    number: &InvoiceNumber,
    (from, to): (&TallyDate, &TallyDate),
) -> String {
    let (type_guid, number) = (type_guid.as_str(), number.as_str());
    let (from, to) = (from.as_str(), to.as_str());
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            "<SVFROMDATE TYPE=\"Date\">{from}</SVFROMDATE><SVTODATE TYPE=\"Date\">{to}</SVTODATE>"
        ),
    );
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Invoice Readback</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE=\"Formulae\" NAME=\"BridgeInvoiceReadback\">$Date &gt;= $$Date:\"{from}\" AND $Date &lt;= $$Date:\"{to}\" AND $VoucherNumber = \"{number}\" AND $GUID:VoucherType:$VoucherTypeName = \"{type_guid}\"</SYSTEM><COLLECTION NAME=\"Bridge Invoice Readback\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>DATE, VOUCHERNUMBER, VOUCHERTYPENAME, REFERENCE, REFERENCEDATE, PARTYLEDGERNAME, PARTYGSTIN, STATENAME, PLACEOFSUPPLY, GSTREGISTRATIONTYPE, ISINVOICE, ISCANCELLED, ISOPTIONAL, GUID, ALTERID, ALLLEDGERENTRIES.*, VCHGSTSTATUSISINCLUDED, VCHGSTSTATUSISUNCERTAIN, VCHGSTSTATUSISEXCLUDED, ISGSTOVERRIDDEN, ISPOSTDATED, GSTREGISTRATION, CMPGSTIN</FETCH><FILTERS>BridgeInvoiceReadback</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ReadLeg {
    pub(super) ledger: String,
    pub(super) amount: String,
    pub(super) deemed_positive: Option<String>,
    /// Bill allocations of the leg: name, type, amount.
    pub(super) allocations: Vec<(Option<String>, Option<String>, String)>,
    pub(super) hsn: LegHsn,
    /// The stock items Tally holds under the leg.
    pub(super) items: LegItems,
}

impl ReadLeg {
    /// The HSN/SAC Tally used for the line: on an item line it is the one Tally
    /// filled on the item's allocation (from the ledger, on the measured book),
    /// and the leg's own elements are empty (§9.16, entry "A stock item under a
    /// ledger entry in the read-back", row 1379-IT, 10 Nov 2026).
    pub(super) fn line_hsn(&self) -> &LegHsn {
        match &self.items {
            LegItems::One(item) => &item.hsn,
            LegItems::None | LegItems::Several => &self.hsn,
        }
    }
}

/// The stock items under one ledger entry. §9.16, entry "A stock item under a
/// ledger entry in the read-back" (row 1379-IT, TallyPrime 7.2,
/// 10 Nov 2026, one amount-only item line on a book with one godown and no
/// batches) found the line read back as its ledger's entry, with the item in
/// one `INVENTORYALLOCATIONS.LIST` under it and no inventory list on the
/// voucher. How Tally answers with two items under one entry is not measured
/// (unverified): this parse groups an item's elements by their list, and it
/// does not rely on that grouping for more than one, so several are only
/// counted, and refused. The test of several is built from the one measured
/// item, repeated.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LegItems {
    None,
    One(Box<ReadItem>),
    Several,
}

/// One stock item under a ledger entry, as §9.16's entry "A stock item under a
/// ledger entry in the read-back" records row 1379-IT reading it back.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ReadItem {
    pub(super) item: EntryText,
    pub(super) deemed_positive: EntryText,
    pub(super) amount: EntryText,
    pub(super) rate: EntryText,
    pub(super) actual_qty: EntryText,
    pub(super) billed_qty: EntryText,
    /// Batch allocations: godown, batch, amount. Tally wrote one, naming the
    /// book's one godown and `Primary Batch`, where the request named neither.
    pub(super) batches: Vec<(Option<String>, Option<String>, String)>,
    /// The line's HSN/SAC, which Tally keeps here on an item line.
    pub(super) hsn: LegHsn,
}

const ITEM: &str = "INVENTORYALLOCATIONS.LIST/";

impl LegItems {
    fn read(entry: &Row) -> Result<Self, InvoiceReadCode> {
        let path = |tag: &str| format!("{ITEM}{tag}");
        // An item is counted by any of the three elements every line carries,
        // present with text or empty. Content with none of them is unmodelled;
        // a whitespace-only list alone holds no item.
        let count = ["STOCKITEMNAME", "ISDEEMEDPOSITIVE", "AMOUNT"]
            .iter()
            .map(|tag| {
                let path = path(tag);
                entry.all(&path).count() + entry.empties.iter().filter(|key| **key == path).count()
            })
            .max()
            .unwrap_or_default();
        if count > 1 {
            return Ok(Self::Several);
        }
        if count == 0 {
            let has_content = entry.fields.iter().any(|(path, _)| path.starts_with(ITEM))
                || entry.empties.iter().any(|path| path.starts_with(ITEM));
            if has_content {
                return Err(InvoiceReadCode::Malformed);
            }
            return Ok(Self::None);
        }
        let batch = |tag: &str| {
            entry
                .all(&path(&format!("BATCHALLOCATIONS.LIST/{tag}")))
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let (godowns, names, amounts) = (batch("GODOWNNAME"), batch("BATCHNAME"), batch("AMOUNT"));
        let batches = (0..godowns.len().max(names.len()).max(amounts.len()))
            .map(|index| {
                (
                    godowns.get(index).cloned(),
                    names.get(index).cloned(),
                    amounts.get(index).cloned().unwrap_or_default(),
                )
            })
            .collect();
        Ok(Self::One(Box::new(ReadItem {
            item: entry.entry_text(&path("STOCKITEMNAME"))?,
            deemed_positive: entry.entry_text(&path("ISDEEMEDPOSITIVE"))?,
            amount: entry.entry_text(&path("AMOUNT"))?,
            rate: entry.entry_text(&path("RATE"))?,
            actual_qty: entry.entry_text(&path("ACTUALQTY"))?,
            billed_qty: entry.entry_text(&path("BILLEDQTY"))?,
            batches,
            hsn: LegHsn::read(entry, ITEM)?,
        })))
    }
}

/// One element of a ledger entry as Tally answered it. Tally writes an element
/// it holds no value for as an empty one (`<GSTHSNNAME/>`), which is not the
/// element missing from the answer; neither is a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EntryText {
    Absent,
    Empty,
    Text(String),
}

/// The HSN/SAC Tally used for a ledger entry, and where it took it from, as
/// the read-back returns them inside every `ALLLEDGERENTRIES.LIST` (§9.16).
/// Tally fills them from the masters when the voucher is saved: Bridge writes
/// none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegHsn {
    /// `GSTHSNNAME`: the code.
    pub(super) code: EntryText,
    /// `HSNSOURCETYPE`: the kind of master it came from (`Ledger`).
    pub(super) source_type: EntryText,
    /// `HSNLEDGERSOURCE`: the ledger it came from.
    pub(super) ledger_source: EntryText,
    /// `HSNGROUPSOURCE`: the group it came from.
    pub(super) group_source: EntryText,
    /// `GSTHSNINFERAPPLICABILITY`: how Tally was to find it.
    pub(super) applicability: EntryText,
}

impl LegHsn {
    /// The five elements at `prefix` below the entry: the entry's own (`""`),
    /// or its stock item's.
    fn read(entry: &Row, prefix: &str) -> Result<Self, InvoiceReadCode> {
        let at = |tag: &str| entry.entry_text(&format!("{prefix}{tag}"));
        Ok(Self {
            code: at("GSTHSNNAME")?,
            source_type: at("HSNSOURCETYPE")?,
            ledger_source: at("HSNLEDGERSOURCE")?,
            group_source: at("HSNGROUPSOURCE")?,
            applicability: at("GSTHSNINFERAPPLICABILITY")?,
        })
    }

    /// Tally names a code and the kind of master it took it from. The code's
    /// digits are not judged.
    pub(super) fn resolved(&self) -> bool {
        matches!(
            (&self.code, &self.source_type),
            (EntryText::Text(_), EntryText::Text(_))
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ReadInvoice {
    /// The voucher-level scalar fields, by tag.
    pub(super) fields: BTreeMap<String, String>,
    pub(super) legs: Vec<ReadLeg>,
}

/// How many vouchers a read-back request returned: none, the one, or several.
/// The caller decides what an absent or a repeated voucher means.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Readback {
    Absent,
    One(ReadInvoice),
    Several,
}

pub(super) fn parse_invoice_readback(xml: &str) -> Result<Readback, InvoiceReadCode> {
    let vouchers = rows(xml, "VOUCHER")?;
    let voucher = match vouchers.as_slice() {
        [] => return Ok(Readback::Absent),
        [voucher] => voucher,
        _ => return Ok(Readback::Several),
    };
    let fields = readback_fields(voucher)?;
    let mut legs = Vec::new();
    for (tag, entry) in &voucher.lists {
        if tag != "ALLLEDGERENTRIES.LIST" {
            continue;
        }
        let names = entry
            .all("BILLALLOCATIONS.LIST/NAME")
            .map(str::to_string)
            .collect::<Vec<_>>();
        let kinds = entry
            .all("BILLALLOCATIONS.LIST/BILLTYPE")
            .map(str::to_string)
            .collect::<Vec<_>>();
        let amounts = entry
            .all("BILLALLOCATIONS.LIST/AMOUNT")
            .map(str::to_string)
            .collect::<Vec<_>>();
        // One allocation per index of the longest of the three lists: a name or a
        // type with no amount beside it is a (blank-amount) allocation, which
        // never equals what was written, instead of being dropped from view.
        let count = names.len().max(kinds.len()).max(amounts.len());
        let allocations = (0..count)
            .map(|index| {
                (
                    names.get(index).cloned(),
                    kinds.get(index).cloned(),
                    amounts.get(index).cloned().unwrap_or_default(),
                )
            })
            .collect();
        legs.push(ReadLeg {
            ledger: entry
                .one("LEDGERNAME")?
                .ok_or(InvoiceReadCode::LegUnnamed)?
                .to_string(),
            amount: entry
                .one("AMOUNT")?
                .ok_or(InvoiceReadCode::LegWithoutAmount)?
                .to_string(),
            deemed_positive: entry.one("ISDEEMEDPOSITIVE")?.map(str::to_string),
            allocations,
            hsn: LegHsn::read(entry, "")?,
            items: LegItems::read(entry)?,
        });
    }
    Ok(Readback::One(ReadInvoice { fields, legs }))
}

/// The voucher-level fields of one read-back voucher, by tag: a field that did
/// not come back, or came back empty, is absent; a repeated one fails the read.
pub(super) fn readback_fields(voucher: &Row) -> Result<BTreeMap<String, String>, InvoiceReadCode> {
    let mut fields = BTreeMap::new();
    for key in [
        "DATE",
        "VOUCHERNUMBER",
        "VOUCHERTYPENAME",
        "REFERENCE",
        "REFERENCEDATE",
        "PARTYLEDGERNAME",
        "PARTYGSTIN",
        "STATENAME",
        "PLACEOFSUPPLY",
        "GSTREGISTRATIONTYPE",
        "ISINVOICE",
        "ISCANCELLED",
        "ISOPTIONAL",
        "GUID",
        "ALTERID",
        "VCHGSTSTATUSISINCLUDED",
        "VCHGSTSTATUSISUNCERTAIN",
        "VCHGSTSTATUSISEXCLUDED",
        "ISGSTOVERRIDDEN",
        "ISPOSTDATED",
        "GSTREGISTRATION",
        "CMPGSTIN",
    ] {
        if let Some(value) = voucher.one(key)? {
            fields.insert(key.to_string(), value.to_string());
        }
    }
    Ok(fields)
}

/// The number of vouchers an answer holds (the status check included).
#[cfg(test)]
pub(super) fn count_vouchers(xml: &str) -> Result<usize, InvoiceReadCode> {
    Ok(rows(xml, "VOUCHER")?.len())
}

/// The company's own GST registrations: a `TaxUnit` collection with no field
/// list. The shape was read on a synthetic lab company, BRIDGE PILOT LAB, with
/// this request's own bytes (two units: the Default Tax Unit and one GST
/// registration whose dated rows carry the state, the registration type and
/// whether it is inactive), and once from the same collection typed by hand
/// and sent as UTF-8; the pilot-lab fixtures hold the first answer.
pub(in crate::agent) fn render_company_registration_request(
    company: &ValidatedCompanyName,
) -> String {
    let static_variables =
        company.xml_static_variables("<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>", "");
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Invoice Tax Units</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><COLLECTION NAME=\"Bridge Invoice Tax Units\" ISMODIFY=\"No\"><TYPE>TaxUnit</TYPE><NATIVEMETHOD>*</NATIVEMETHOD></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

/// The registration an invoice is issued under: the one GST unit in force on
/// the invoice date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CompanyRegistration {
    pub(super) gstin: String,
    /// The state of the registration's dated row in force: the supplier's
    /// state for the place-of-supply rule.
    pub(super) state: String,
}

/// Why a tax-unit answer gives no registration: the book does not hold one
/// this build can issue under (a refusal), or the answer itself cannot be
/// read (a failed read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RegistrationOutcome {
    Refused(InvoiceCompanyRegistrationCode),
    Failed(InvoiceReadCode),
}

/// The company's GST registration in force on `as_of` (`YYYYMMDD`), from the
/// tax-unit answer. A GST unit is a row whose `TAXTYPE` attribute, `USEDFOR`,
/// `GSTREGNUMBER` or dated `GSTREGISTRATIONDETAILS.LIST` says so, and all of
/// them must; its dated row in force is the latest one on or before `as_of`
/// (document order is not assumed to be date order). Exactly one unit may be
/// in force, its row not inactive and Regular, with a valid GSTIN of the
/// row's state, equal to the unit's `TAXREGISTRATION`. Nothing is defaulted: a missing field refuses, and the
/// unit-level type, state and dates are never read (empty on a registered
/// unit). A row whose GUID is not the company's refuses the whole answer, so a
/// unit is never dropped from the count; a row with no GUID, and an answer with
/// no unit at all, not even the default one, are failed reads.
pub(super) fn parse_company_registration(
    xml: &str,
    company_guid: &str,
    as_of: &str,
) -> Result<CompanyRegistration, RegistrationOutcome> {
    use RegistrationOutcome::{Failed, Refused};
    let units = rows(xml, "TAXUNIT").map_err(Failed)?;
    if units.is_empty() {
        return Err(Failed(InvoiceReadCode::CompanyRegistrationUnread));
    }
    let prefix = format!("{}-", company_guid.to_ascii_lowercase());
    let mut found = 0;
    let mut inactive = false;
    let mut in_force = Vec::new();
    for unit in &units {
        let guid = unit
            .one("GUID")
            .map_err(Failed)?
            .ok_or(Failed(InvoiceReadCode::TaxUnitWithoutGuid))?;
        if !guid.to_ascii_lowercase().starts_with(&prefix) {
            return Err(Refused(InvoiceCompanyRegistrationCode::Unbound));
        }
        let gstin = unit.one("GSTREGNUMBER").map_err(Failed)?;
        let dated = unit
            .lists
            .iter()
            .filter(|(name, row)| name == "GSTREGISTRATIONDETAILS.LIST" && !row.fields.is_empty())
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        let markers = [
            unit.attributes.get("TAXTYPE").map(String::as_str) == Some("GST"),
            unit.one("USEDFOR").map_err(Failed)? == Some("GST"),
            gstin.is_some(),
            !dated.is_empty(),
        ];
        if !markers.contains(&true) {
            continue;
        }
        found += 1;
        if markers.contains(&false) {
            return Err(Refused(InvoiceCompanyRegistrationCode::Inconsistent));
        }
        let mut rows_by_date = Vec::new();
        for row in dated {
            let fields = (
                row.one("FROMDATE").map_err(Failed)?,
                row.one("STATE").map_err(Failed)?,
                row.one("REGISTRATIONTYPE").map_err(Failed)?,
                row.one("ISINACTIVE").map_err(Failed)?,
            );
            let (Some(from), Some(state), Some(kind), Some(flag @ ("Yes" | "No"))) = fields else {
                return Err(Refused(InvoiceCompanyRegistrationCode::Incomplete));
            };
            if bridge_tally_core::TallyDate::parse(from).is_err() || !super::is_state_name(state) {
                return Err(Refused(InvoiceCompanyRegistrationCode::Incomplete));
            }
            rows_by_date.push((from, state, kind, flag == "Yes"));
        }
        rows_by_date.sort_unstable();
        if rows_by_date.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(Refused(InvoiceCompanyRegistrationCode::Inconsistent));
        }
        match rows_by_date.iter().rev().find(|row| row.0 <= as_of) {
            None => {}
            Some(&(_, _, _, true)) => inactive = true,
            Some(&(_, state, kind, false)) => in_force.push((unit, gstin, state, kind)),
        }
    }
    let (unit, gstin, state, kind) = match in_force.as_slice() {
        [one] => *one,
        [] if found == 0 => return Err(Refused(InvoiceCompanyRegistrationCode::Absent)),
        [] if inactive => return Err(Refused(InvoiceCompanyRegistrationCode::Inactive)),
        [] => return Err(Refused(InvoiceCompanyRegistrationCode::NotYetInForce)),
        _ => return Err(Refused(InvoiceCompanyRegistrationCode::Ambiguous)),
    };
    if kind != "Regular" {
        return Err(Refused(InvoiceCompanyRegistrationCode::NotRegular));
    }
    let gstin = gstin.unwrap_or_default();
    // A GSTIN is held once per unit and is not dated, so after a change an
    // earlier invoice would be issued under the new one.
    let consistent = unit.one("GSTOLDREGNUMBER").map_err(Failed)?.is_none()
        && unit
            .attributes
            .get("TAXREGISTRATION")
            .is_some_and(|attribute| attribute == gstin)
        && super::gstin_valid(gstin)
        && super::gstin_state(gstin) == Some(state);
    if !consistent {
        return Err(Refused(InvoiceCompanyRegistrationCode::Inconsistent));
    }
    Ok(CompanyRegistration {
        gstin: gstin.to_string(),
        state: state.to_string(),
    })
}

// ---- The ledger rates read (#1342, W7, 10 Oct 2026) ----

/// The ledger listing the tax check reads: the listing the build already reads
/// for each ledger's group, duty head and GSTIN, with the four fields that
/// hold a ledger's GST rate and rounding (`GSTDETAILS.LIST`,
/// `RATEOFTAXCALCULATION`, `ROUNDINGMETHOD`, `ROUNDINGLIMIT`) added and
/// nothing else changed. Sent in UTF-16 on a licensed TallyPrime 7.1 Silver
/// synthetic company on 10 Oct 2026, it was answered with the fields (the
/// `pilot-lab` fixtures). The three fields of the HSN/SAC check
/// (`HSNDETAILS.LIST`, `GSTTYPEOFSUPPLY`, `GSTAPPLICABLE`) follow them, as
/// the lab answered them on 12 Oct 2026 on the unrestricted request (lab
/// request set W16, the `pilot-lab-ledger-rates-hsn` fixture;
/// `GSTTYPEOFSUPPLY` and `GSTAPPLICABLE` are for the code warnings that
/// follow). Since #1331 the code sends the request restricted to the named ledgers
/// (`render_ledger_rates_request_for_ledgers`); §9.16, "the rates request the
/// code sends", says what the lab has and has not answered of it. `window` is
/// the financial year's start and the invoice date, as the request that was
/// measured carried them (a ledger's rate rows came back whole; whether the
/// window changes them was not tried).
#[cfg(test)]
fn render_ledger_rates_request(
    company: &ValidatedCompanyName,
    window: (&TallyDate, &TallyDate),
) -> String {
    render_ledger_rates(
        company,
        window,
        bridge_tally_protocol::native_outstandings::parent_filter_parts(None),
    )
}

/// [`render_ledger_rates_request`] restricted to the ledgers one
/// [`LedgerGuidPart`](bridge_tally_protocol::ledger_guid_part::LedgerGuidPart)
/// names, through the same `SYSTEM` formula and `FILTERS` element a parent
/// part's request carries (#1331). The fetch list is the unfiltered request's,
/// unchanged. The lab answered it with exactly the named ledgers' rows, each
/// byte-identical to the same ledger's row of the parent-filtered answer, at
/// 18, 10,018 and 20,018 ledgers (`lab/1331-scoped-masters-answers`, 31 Oct
/// 2026).
pub(in crate::agent) fn render_ledger_rates_request_for_ledgers(
    company: &ValidatedCompanyName,
    window: (&TallyDate, &TallyDate),
    part: &bridge_tally_protocol::ledger_guid_part::LedgerGuidPart,
) -> String {
    render_ledger_rates(
        company,
        window,
        bridge_tally_protocol::native_outstandings::ledger_guid_filter_parts(part),
    )
}

fn render_ledger_rates(
    company: &ValidatedCompanyName,
    window: (&TallyDate, &TallyDate),
    (formula, filters): (String, String),
) -> String {
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            "<SVFROMDATE TYPE=\"Date\">{from}</SVFROMDATE><SVTODATE TYPE=\"Date\">{to}</SVTODATE>",
            from = window.0.as_str(),
            to = window.1.as_str(),
        ),
    );
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>List of Ledgers</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE>{formula}<COLLECTION NAME=\"List of Ledgers\" ISMODIFY=\"Yes\"><FETCH>NAME, GUID, REMOTEID, MASTERID, ALTERID, PARENT, PARTYGSTIN, INCOMETAXNUMBER, NAMEONPAN, LEDPINCODE, LEDGSTPINCODE, MSMEREGNUMBER, LEDUDYAMREGNUMBER, BANKACCHOLDERNAME, BANKDETAILS, IFSCODE, EMAIL, LEDGERPHONE, STATENAME, LEDADDRESS.LIST, TAXTYPE, GSTDUTYHEAD, OPENINGBALANCE, LEDGSTREGDETAILS.LIST, GSTDETAILS.LIST, RATEOFTAXCALCULATION, ROUNDINGMETHOD, ROUNDINGLIMIT, HSNDETAILS.LIST, GSTTYPEOFSUPPLY, GSTAPPLICABLE</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE>{filters}</COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

/// One element of an answer with its attributes, text and children, kept
/// whole so a field that is present but empty stays different from one that is
/// absent (`rows` keeps empty leaves on their containing row; the rate rows
/// depend on the difference).
#[derive(Debug, Default)]
struct Node {
    name: String,
    attributes: BTreeMap<String, String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    /// The text of the one child named `name`: `Ok(None)` when absent, an
    /// error when repeated. Whitespace and the control characters Tally
    /// writes before some values (`&#4; Any`) are not part of the value.
    fn text_of(&self, name: &str) -> Result<Option<String>, InvoiceReadCode> {
        let mut found = self.children.iter().filter(|child| child.name == name);
        let first = found.next().map(|child| clean(&child.text));
        if found.next().is_some() {
            return Err(InvoiceReadCode::FieldRepeated);
        }
        Ok(first)
    }

    /// [`Self::text_of`] without the cleaning of control-character markers and
    /// without trimming: the text a catalogue row of the same element carries
    /// (it keeps a `PARENT` verbatim), so the two compare byte for byte.
    /// `None` for an absent element or one holding only whitespace.
    fn raw_text_of(&self, name: &str) -> Result<Option<String>, InvoiceReadCode> {
        let mut found = self.children.iter().filter(|child| child.name == name);
        let first = found
            .next()
            .map(|child| child.text.clone())
            .filter(|text| !text.trim().is_empty());
        if found.next().is_some() {
            return Err(InvoiceReadCode::FieldRepeated);
        }
        Ok(first)
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }
}

/// A value as Tally means it: the numeric reference to a control character it
/// writes before some values (`&#4; Any`), which `mark_forbidden_numeric_references`
/// turns into the replacement character and `#4;`, and the whitespace around
/// it, are not part of the value.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\u{fffd}') {
        out.push_str(&rest[..at]);
        let after = &rest[at + '\u{fffd}'.len_utf8()..];
        let digits = after
            .strip_prefix('#')
            .map(|tail| tail.bytes().take_while(u8::is_ascii_digit).count());
        match digits {
            Some(count) if count > 0 && after[1 + count..].starts_with(';') => {
                rest = &after[1 + count + 1..];
            }
            _ => {
                out.push('\u{fffd}');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.trim_matches(|c: char| c.is_whitespace() || c.is_control())
        .to_string()
}

/// An element with its name and attributes, whether written with a closing
/// tag or as an empty element.
fn element(start: &quick_xml::events::BytesStart<'_>) -> Result<Node, InvoiceReadCode> {
    let mut node = Node {
        name: start.name().as_ref().to_string(),
        ..Node::default()
    };
    for attribute in start.attributes().with_checks(true) {
        let attribute = attribute.map_err(|_| InvoiceReadCode::Malformed)?;
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|_| InvoiceReadCode::Malformed)?;
        node.attributes
            .insert(attribute.key.as_ref().to_string(), value.into_owned());
    }
    Ok(node)
}

/// The answer as a tree, under the same envelope rules as `rows`: a success
/// status, a collection that came back, numeric references to control
/// characters marked first.
fn parse_tree(xml: &str) -> Result<Node, InvoiceReadCode> {
    let xml = bridge_tally_protocol::mark_forbidden_numeric_references(xml);
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut stack: Vec<Node> = vec![Node::default()];
    loop {
        match reader
            .read_event()
            .map_err(|_| InvoiceReadCode::Malformed)?
        {
            Event::Start(start) => stack.push(element(&start)?),
            Event::Empty(empty) => {
                let node = element(&empty)?;
                stack
                    .last_mut()
                    .ok_or(InvoiceReadCode::Malformed)?
                    .children
                    .push(node);
            }
            Event::Text(chunk) => {
                stack
                    .last_mut()
                    .ok_or(InvoiceReadCode::Malformed)?
                    .text
                    .push_str(&chunk);
            }
            Event::GeneralRef(reference) => {
                let name: &str = &reference;
                let text = entity(name).ok_or(InvoiceReadCode::Malformed)?;
                stack
                    .last_mut()
                    .ok_or(InvoiceReadCode::Malformed)?
                    .text
                    .push_str(&text);
            }
            Event::End(_) => {
                let node = stack.pop().ok_or(InvoiceReadCode::Malformed)?;
                stack
                    .last_mut()
                    .ok_or(InvoiceReadCode::Malformed)?
                    .children
                    .push(node);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let [root] = <[Node; 1]>::try_from(stack).map_err(|_| InvoiceReadCode::Malformed)?;
    let [envelope] =
        <[Node; 1]>::try_from(root.children).map_err(|_| InvoiceReadCode::Malformed)?;
    if envelope.name != "ENVELOPE" {
        return Err(InvoiceReadCode::Malformed);
    }
    let status = envelope
        .all("HEADER")
        .next()
        .and_then(|header| header.text_of("STATUS").ok().flatten());
    if status.as_deref() != Some("1") {
        return Err(InvoiceReadCode::StatusNotSuccess);
    }
    Ok(envelope)
}

/// A ledger's rate for one head in one state-wise row: the head's name, how
/// Tally values it, and the rate when the row carries one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HeadRate {
    pub(super) head: String,
    pub(super) valuation: Option<String>,
    pub(super) rate: Option<String>,
}

/// One state-wise block of a dated GST row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StateRates {
    pub(super) state: Option<String>,
    pub(super) heads: Vec<HeadRate>,
}

/// One dated `GSTDETAILS.LIST` row of a ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GstRow {
    pub(super) applicable_from: Option<String>,
    pub(super) taxability: Option<String>,
    pub(super) source: Option<String>,
    pub(super) states: Vec<StateRates>,
    /// Which of the measured shapes the row has, decided here once.
    pub(super) shape: RowShape,
    /// The row holds no attribute, no element and no text, as the lab's
    /// round-off ledger's row read (`BRIDGE Round Off`, the `pilot-lab` rate
    /// listing).
    pub(super) empty: bool,
}

/// The shape of a dated GST row, as the lab's rows read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowShape {
    /// Nothing but the elements the lab's rows carried (10 Oct 2026, fourteen
    /// ledgers) and an empty slab-rate list.
    Plain,
    /// A plain row but for one `GSTRATEPERUNIT` reading `0` (after cleaning)
    /// in every rate row of every state-wise block, and at least one rate row.
    /// The lab measured it on 24 Nov 2026 (row 2162-RW, two service sales
    /// ledgers): after the voucher lists of their two HSN/SAC codes were
    /// opened from GSTR-1's HSN summary, Tally answered so for both ledgers
    /// until the company was shut and loaded again, and their Cess and State
    /// Cess rows then carried a rate of `0`. No other field changed (protocol
    /// reference §12a.31).
    ZeroPerUnit,
    /// Anything else: a child of the row, of a state-wise block or of a rate
    /// row outside the measured set, a slab-rate list that is not empty, or a
    /// `GSTRATEPERUNIT` that is missing from some rate rows, repeated, holds
    /// an element or reads anything but `0`.
    Unmeasured,
}

/// What the rate listing says of one ledger. Each field is the text Tally
/// returned, or `None` when the element was absent: an absent field, an empty
/// one and a zero are three different answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::agent::agent_import) struct LedgerRateRow {
    pub(super) gst_rows: Vec<GstRow>,
    pub(super) rate_of_tax_calculation: Option<String>,
    pub(super) rounding_method: Option<String>,
    pub(super) rounding_limit: Option<String>,
    /// The ledger's HSN/SAC rows, for the HSN/SAC check. A defect in them
    /// (a repeated element) is kept here rather than failing the listing, so
    /// it refuses a sales ledger only, never an invoice through its party or
    /// tax ledger.
    pub(super) hsn: Result<HsnRows, InvoiceReadCode>,
    /// The ledger's type of supply, for the HSN/SAC warnings only.
    pub(super) supply: SupplyType,
}

/// The elements the lab's GST rows carried (10 Oct 2026, fourteen ledgers),
/// at each level of a row; anything else marks the row unmeasured.
const GST_ROW_CHILDREN: &[&str] = &[
    "APPLICABLEFROM",
    "GSTINELIGIBLEITC",
    "SRCOFGSTDETAILS",
    "STATEWISEDETAILS.LIST",
    "TAXABILITY",
];
const STATE_BLOCK_CHILDREN: &[&str] = &["GSTSLABRATES.LIST", "RATEDETAILS.LIST", "STATENAME"];
const HEAD_RATE_CHILDREN: &[&str] = &["GSTRATE", "GSTRATEDUTYHEAD", "GSTRATEVALUATIONTYPE"];
/// The rate row's per-unit field, admitted only as [`RowShape::ZeroPerUnit`].
const PER_UNIT: &str = "GSTRATEPERUNIT";

/// The rate listing by ledger name, for the ledgers an invoice names. Every
/// row of the answer must carry the verified company's GUID (the
/// `BRIDGECOMPANYGUID` compute) and a name; the rows of the named ledgers are
/// read in full, and a name two of them claim refuses the answer. Of any other
/// ledger's row only its name, GUID and parent are read (the scope proves the
/// rows against the catalogue), so one unrelated ledger's rate fields cannot
/// fail an invoice.
#[cfg(test)]
pub(super) fn parse_ledger_rates(
    xml: &str,
    company_guid: &str,
    wanted: &[&str],
) -> Result<BTreeMap<String, LedgerRateRow>, InvoiceReadCode> {
    parse_ledger_rates_and_rows(xml, company_guid, wanted).map(|(rates, _)| rates)
}

/// One row of a rate listing as the scope's proof reads it: the
/// row's `NAME` attribute, its GUID and its immediate `PARENT`, the last two
/// as the answer wrote them (no cleaning: the parent is compared exactly with
/// the catalogue's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ListedLedger {
    pub(super) name: String,
    /// `None` when the row carries none: the scope's proof refuses it there,
    /// and a rate read that asks for no proof is not stopped by it.
    pub(super) guid: Option<String>,
    pub(super) parent: Option<String>,
}

/// [`parse_ledger_rates`], and with it the identity of every row the answer
/// holds, in answer order: a scoped read is only believed when those rows are
/// exactly the scope's (#1331). Every row is named: a row with no name fails
/// the read (`invoice_ledger_rates_row_unnamed`) before it is listed, so the
/// list never holds a row the proof cannot match by name.
pub(super) fn parse_ledger_rates_and_rows(
    xml: &str,
    company_guid: &str,
    wanted: &[&str],
) -> Result<(BTreeMap<String, LedgerRateRow>, Vec<ListedLedger>), InvoiceReadCode> {
    let envelope = parse_tree(xml)?;
    let body = envelope
        .all("BODY")
        .next()
        .and_then(|body| body.all("DATA").next())
        .ok_or(InvoiceReadCode::CollectionAbsent)?;
    let collection = body
        .all("COLLECTION")
        .next()
        .ok_or(InvoiceReadCode::CollectionAbsent)?;
    // The request names ledgers the catalogue of this check holds, and the
    // compliance listing read before it holds them too, so an answer with none
    // (the lab's answer to a filter naming no ledger of the book is a complete
    // envelope with an empty collection) means the read went wrong or the
    // ledgers went away since: never "no ledger has a rate". It fails closed.
    if collection.all("LEDGER").next().is_none() {
        return Err(InvoiceReadCode::LedgerRatesListingEmpty);
    }
    let mut out = BTreeMap::new();
    let mut listed = Vec::new();
    for ledger in collection.all("LEDGER") {
        let bound = ledger.text_of("BRIDGECOMPANYGUID");
        if !bound.is_ok_and(|guid| guid.is_some_and(|guid| guid.eq_ignore_ascii_case(company_guid)))
        {
            return Err(InvoiceReadCode::LedgerRatesCompanyMismatch);
        }
        // Every row of the lab's listing was named; one that is not cannot be
        // told apart from a ledger the invoice names, so the read failed.
        let Some(name) = ledger.attributes.get("NAME").cloned() else {
            return Err(InvoiceReadCode::LedgerRatesRowUnnamed);
        };
        listed.push(ListedLedger {
            name: name.clone(),
            guid: ledger.text_of("GUID")?.filter(|guid| !guid.is_empty()),
            parent: ledger.raw_text_of("PARENT")?,
        });
        if !wanted.contains(&name.as_str()) {
            continue;
        }
        let mut gst_rows = Vec::new();
        for details in ledger.all("GSTDETAILS.LIST") {
            let mut unmeasured = details
                .children
                .iter()
                .any(|child| !GST_ROW_CHILDREN.contains(&child.name.as_str()));
            // Rate rows, and those of them with one zero per-unit field.
            let (mut rate_rows, mut zero_per_unit_rows) = (0_usize, 0_usize);
            let mut states = Vec::new();
            for state in details.all("STATEWISEDETAILS.LIST") {
                unmeasured |= state
                    .children
                    .iter()
                    .any(|child| !STATE_BLOCK_CHILDREN.contains(&child.name.as_str()));
                unmeasured |= state
                    .all("GSTSLABRATES.LIST")
                    .any(|slabs| !slabs.children.is_empty() || !clean(&slabs.text).is_empty());
                let mut heads = Vec::new();
                for detail in state.all("RATEDETAILS.LIST") {
                    unmeasured |= detail.children.iter().any(|child| {
                        child.name != PER_UNIT && !HEAD_RATE_CHILDREN.contains(&child.name.as_str())
                    });
                    rate_rows += 1;
                    match detail.all(PER_UNIT).collect::<Vec<_>>().as_slice() {
                        [] => {}
                        [one] if one.children.is_empty() && clean(&one.text) == "0" => {
                            zero_per_unit_rows += 1;
                        }
                        _ => unmeasured = true,
                    }
                    heads.push(HeadRate {
                        head: detail
                            .text_of("GSTRATEDUTYHEAD")?
                            .ok_or(InvoiceReadCode::LedgerRatesHeadUnnamed)?,
                        valuation: detail.text_of("GSTRATEVALUATIONTYPE")?,
                        rate: detail.text_of("GSTRATE")?,
                    });
                }
                states.push(StateRates {
                    state: state.text_of("STATENAME")?,
                    heads,
                });
            }
            gst_rows.push(GstRow {
                applicable_from: details.text_of("APPLICABLEFROM")?,
                taxability: details.text_of("TAXABILITY")?,
                source: details.text_of("SRCOFGSTDETAILS")?,
                states,
                shape: if unmeasured {
                    RowShape::Unmeasured
                } else if zero_per_unit_rows == 0 {
                    RowShape::Plain
                } else if zero_per_unit_rows == rate_rows {
                    RowShape::ZeroPerUnit
                } else {
                    RowShape::Unmeasured
                },
                empty: details.attributes.is_empty()
                    && details.children.is_empty()
                    && clean(&details.text).is_empty(),
            });
        }
        let row = LedgerRateRow {
            gst_rows,
            rate_of_tax_calculation: ledger.text_of("RATEOFTAXCALCULATION")?,
            rounding_method: ledger.text_of("ROUNDINGMETHOD")?,
            rounding_limit: ledger.text_of("ROUNDINGLIMIT")?,
            hsn: hsn::hsn_rows(ledger),
            supply: SupplyType::of(ledger),
        };
        if out.insert(name, row).is_some() {
            return Err(InvoiceReadCode::LedgerRatesNameRepeated);
        }
    }
    Ok((out, listed))
}

// ---- The HSN/SAC check's two other reads (#691, W16, 12 Oct 2026) ----

#[path = "agent_import_invoice_hsn.rs"]
mod hsn;
pub(in crate::agent::agent_import) use hsn::HsnWarning;
#[cfg(test)]
pub(super) use hsn::HsnWarningCode;
pub(super) use hsn::{
    hsn_warnings, parse_company_hsn, parse_group_hsn, resolve_hsn, CompanyGst, HsnLevel, HsnRows,
    HsnStep, SupplyType, NOT_MEASURED as HSN_NOT_MEASURED,
};

/// The group listing the build's compliance read already sends (the
/// `List of Groups` snapshot, bound to the company by GUID) with
/// `HSNDETAILS.LIST` added to its field list and nothing else changed, as the
/// lab answered it on 12 Oct 2026 (lab request set W16, the
/// `pilot-lab-groups-hsn` fixture: one `HSNDETAILS.LIST` per group, empty on a
/// group with no code).
pub(in crate::agent) fn render_group_hsn_request(company: &ValidatedCompanyName) -> String {
    let static_variables =
        company.xml_static_variables("<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>", "");
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>List of Groups</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><COLLECTION NAME=\"List of Groups\" ISMODIFY=\"Yes\"><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, RESERVEDNAME, HSNDETAILS.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
    )
}

#[cfg(test)]
#[path = "agent_import_invoice_wire_tests.rs"]
mod tests;
