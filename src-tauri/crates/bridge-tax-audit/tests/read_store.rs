// SPDX-License-Identifier: Apache-2.0
//! Storage-neutral C3 controls. The existing consumer and parity suites keep exercising the
//! directory adapter; these tests prove the same reader refuses corrupt or absent keyed blobs.

mod common;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Cursor;

use bridge_tax_audit::read::{Read, ReadStore};
use bridge_tax_audit::Result;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

struct MemoryStore {
    manifest: Vec<u8>,
    blobs: BTreeMap<String, Vec<u8>>,
}

impl MemoryStore {
    fn synthetic() -> Self {
        let root = common::fixtures().join("synthetic-read");
        let manifest = std::fs::read(root.join("manifest.json")).unwrap();
        let parsed: Value = serde_json::from_slice(&manifest).unwrap();
        let mut blobs = BTreeMap::new();
        for part in parsed["parts"].as_array().unwrap() {
            for key in ["response", "request"] {
                let blob = &part[key];
                if blob["stored"] == Value::Bool(false) {
                    continue;
                }
                if let Some(path) = blob["path"].as_str() {
                    blobs.insert(path.to_string(), std::fs::read(root.join(path)).unwrap());
                }
            }
        }
        Self { manifest, blobs }
    }

    fn manifest(&self) -> Value {
        serde_json::from_slice(&self.manifest).unwrap()
    }

    fn set_manifest(&mut self, manifest: &Value) {
        self.manifest = serde_json::to_vec(manifest).unwrap();
    }

    fn handle(&self) -> (String, String) {
        (
            self.manifest()["read_id"].as_str().unwrap().to_string(),
            hex(&self.manifest),
        )
    }
}

impl ReadStore for MemoryStore {
    fn manifest_bytes(&self) -> Result<Box<dyn std::io::Read + '_>> {
        Ok(Box::new(Cursor::new(self.manifest.clone())))
    }

    fn stored_blob(&self, path: &str) -> Result<Option<Box<dyn std::io::Read + '_>>> {
        Ok(self
            .blobs
            .get(path)
            .cloned()
            .map(|bytes| Box::new(Cursor::new(bytes)) as Box<dyn std::io::Read>))
    }
}

struct ExclusiveManifest<'a> {
    inner: Cursor<Vec<u8>>,
    held: &'a Cell<bool>,
}

impl std::io::Read for ExclusiveManifest<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        std::io::Read::read(&mut self.inner, buffer)
    }
}

impl Drop for ExclusiveManifest<'_> {
    fn drop(&mut self) {
        self.held.set(false);
    }
}

struct ExclusiveStore {
    inner: MemoryStore,
    manifest_held: Cell<bool>,
}

impl ReadStore for ExclusiveStore {
    fn manifest_bytes(&self) -> Result<Box<dyn std::io::Read + '_>> {
        assert!(
            !self.manifest_held.replace(true),
            "the manifest resource must be released before it is reopened"
        );
        Ok(Box::new(ExclusiveManifest {
            inner: Cursor::new(self.inner.manifest.clone()),
            held: &self.manifest_held,
        }))
    }

    fn stored_blob(&self, path: &str) -> Result<Option<Box<dyn std::io::Read + '_>>> {
        if self.manifest_held.get() {
            return Err(bridge_tax_audit::AuditError::Config(
                "manifest resource is still held".to_string(),
            ));
        }
        self.inner.stored_blob(path)
    }
}

fn hex(bytes: &[u8]) -> String {
    bridge_tax_audit::canonical::hex(&Sha256::digest(bytes))
}

fn part_mut<'a>(manifest: &'a mut Value, id: &str) -> &'a mut Value {
    manifest["parts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|part| part["id"] == id)
        .unwrap()
}

fn code(result: Result<Read>) -> &'static str {
    match result {
        Err(error) => error
            .code()
            .unwrap_or_else(|| panic!("not a rule refusal: {error}")),
        Ok(_) => panic!("the read was admitted"),
    }
}

fn open(store: &MemoryStore) -> Result<Read> {
    let (read_id, manifest_sha256) = store.handle();
    Read::open_from(store, &read_id, &manifest_sha256)
}

#[test]
fn an_in_memory_store_admits_the_same_synthetic_read_as_the_directory_adapter() {
    assert!(open(&MemoryStore::synthetic()).is_ok());
}

#[test]
fn manifest_reader_is_released_before_the_store_opens_blobs() {
    let store = ExclusiveStore {
        inner: MemoryStore::synthetic(),
        manifest_held: Cell::new(false),
    };
    let (read_id, manifest_sha256) = store.inner.handle();
    assert!(Read::open_from(&store, &read_id, &manifest_sha256).is_ok());
    assert!(!store.manifest_held.get());
}

#[test]
fn a_missing_declared_blob_is_refused() {
    let mut store = MemoryStore::synthetic();
    let manifest = store.manifest();
    let path = manifest["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["id"] == "vouchers-2025-04-01")
        .unwrap()["response"]["path"]
        .as_str()
        .unwrap();
    store.blobs.remove(path);
    assert_eq!(code(open(&store)), "C3-missing");
}

#[test]
fn stored_hash_and_length_mismatches_are_refused() {
    let mut hash_store = MemoryStore::synthetic();
    let mut hash_manifest = hash_store.manifest();
    part_mut(&mut hash_manifest, "vouchers-2025-04-01")["response"]["stored_sha256"] =
        json!("0".repeat(64));
    hash_store.set_manifest(&hash_manifest);
    assert_eq!(code(open(&hash_store)), "C3-stored-hash");

    let mut length_store = MemoryStore::synthetic();
    let mut length_manifest = length_store.manifest();
    let stored_bytes = part_mut(&mut length_manifest, "vouchers-2025-04-01")["response"]
        ["stored_bytes"]
        .as_u64()
        .unwrap();
    part_mut(&mut length_manifest, "vouchers-2025-04-01")["response"]["stored_bytes"] =
        json!(stored_bytes + 1);
    length_store.set_manifest(&length_manifest);
    assert_eq!(code(open(&length_store)), "C3-stored-hash");
}

#[test]
fn decoded_hash_and_length_mismatches_are_refused() {
    let mut hash_store = MemoryStore::synthetic();
    let mut hash_manifest = hash_store.manifest();
    part_mut(&mut hash_manifest, "vouchers-2025-04-01")["response"]["sha256"] =
        json!("0".repeat(64));
    hash_store.set_manifest(&hash_manifest);
    assert_eq!(code(open(&hash_store)), "C3-content-hash");

    let mut length_store = MemoryStore::synthetic();
    let mut length_manifest = length_store.manifest();
    let bytes = part_mut(&mut length_manifest, "vouchers-2025-04-01")["response"]["bytes"]
        .as_u64()
        .unwrap();
    part_mut(&mut length_manifest, "vouchers-2025-04-01")["response"]["bytes"] = json!(bytes + 1);
    length_store.set_manifest(&length_manifest);
    assert_eq!(code(open(&length_store)), "C3-content-hash");
}

#[test]
fn a_manifest_that_does_not_match_the_supplied_handle_is_refused() {
    let store = MemoryStore::synthetic();
    let (read_id, _) = store.handle();
    assert_eq!(
        code(Read::open_from(&store, &read_id, &"0".repeat(64))),
        "C1-handle"
    );
}

/// A ledger master of a read carries its own PAN, and the GSTIN in force on the period's LAST day
/// from its dated registrations (not the first, not the one at the period's start).
#[test]
fn a_ledger_of_a_read_carries_its_pan_and_the_gstin_in_force_on_the_period_end() {
    let mut store = MemoryStore::synthetic();
    let bytes = store.blobs["parts/ledgers.xml"].clone();
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let text = String::from_utf16(&units).unwrap();
    let extra = "<INCOMETAXNUMBER>PAN-READ-1</INCOMETAXNUMBER>\
        <LEDGSTREGDETAILS.LIST><APPLICABLEFROM>20250401</APPLICABLEFROM><GSTIN>G-AT-START</GSTIN></LEDGSTREGDETAILS.LIST>\
        <LEDGSTREGDETAILS.LIST><APPLICABLEFROM>20251201</APPLICABLEFROM><GSTIN>G-IN-FORCE-AT-END</GSTIN></LEDGSTREGDETAILS.LIST>\
        <LEDGSTREGDETAILS.LIST><APPLICABLEFROM>20260401</APPLICABLEFROM><GSTIN>G-AFTER-END</GSTIN></LEDGSTREGDETAILS.LIST>";
    // The first ledger element of the data, not the `<LEDGER>0</LEDGER>` count in the header.
    let data_at = text.find("<DATA>").unwrap();
    let (head, data) = text.split_at(data_at);
    let edited = format!(
        "{head}{}",
        data.replacen("</LEDGER>", &format!("{extra}</LEDGER>"), 1)
    );
    assert_ne!(edited, text);
    let new_bytes: Vec<u8> = edited.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut manifest = store.manifest();
    let response = &mut part_mut(&mut manifest, "ledgers")["response"];
    response["sha256"] = json!(hex(&new_bytes));
    response["stored_sha256"] = json!(hex(&new_bytes));
    response["bytes"] = json!(new_bytes.len());
    response["stored_bytes"] = json!(new_bytes.len());
    store
        .blobs
        .insert("parts/ledgers.xml".to_string(), new_bytes);
    store.set_manifest(&manifest);
    let read = open(&store).unwrap();
    let book = bridge_tax_audit::book::load_book(&read, "Invented").unwrap();
    let mine: Vec<_> = book
        .ledgers
        .values()
        .filter(|l| l.pan == "PAN-READ-1")
        .collect();
    assert_eq!(mine.len(), 1, "exactly the edited ledger carries the PAN");
    assert_eq!(mine[0].gstin, "G-IN-FORCE-AT-END");
}

/// Replaces one part's stored bytes (identity storage) and re-hashes it in the manifest.
fn replace_part(store: &mut MemoryStore, id: &str, path: &str, bytes: Vec<u8>) {
    let mut manifest = store.manifest();
    let response = &mut part_mut(&mut manifest, id)["response"];
    response["sha256"] = json!(hex(&bytes));
    response["stored_sha256"] = json!(hex(&bytes));
    response["bytes"] = json!(bytes.len());
    response["stored_bytes"] = json!(bytes.len());
    store.blobs.insert(path.to_string(), bytes);
    store.set_manifest(&manifest);
}

/// #1486: `load_book` reads the opening stock POP-3 adds from the read itself: the company's
/// integration flag, the stock items' opening values, and the trial balance's window against the
/// books' first day. The synthetic read keeps no integrated inventory, so it has none.
#[test]
fn a_read_with_integrated_inventory_carries_its_opening_stock() {
    use bridge_tax_audit::book::{load_book, OpeningStock, OpeningStockUnknown};
    let plain = load_book(&open(&MemoryStore::synthetic()).unwrap(), "Invented").unwrap();
    assert_eq!(plain.opening_stock, OpeningStock::NotApplicable);

    let mut store = MemoryStore::synthetic();
    let company = String::from_utf8(store.blobs["parts/company_object.xml"].clone()).unwrap();
    let integrated = company.replacen(">No</ISINTEGRATED>", ">Yes</ISINTEGRATED>", 1);
    assert_ne!(integrated, company);
    replace_part(
        &mut store,
        "company",
        "parts/company_object.xml",
        integrated.into_bytes(),
    );
    let items = "<ENVELOPE><BODY><DATA><COLLECTION><STOCKITEM NAME=\"Hinge\">\
        <OPENINGVALUE>-900.00</OPENINGVALUE></STOCKITEM></COLLECTION></DATA></BODY></ENVELOPE>";
    replace_part(
        &mut store,
        "stock-items",
        "parts/stock_items.xml",
        items.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    );
    let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
    assert_eq!(book.opening_stock, OpeningStock::Valued(90_000));

    // The same read whose books begin a year before its trial balance: the items' opening
    // values stand on that earlier day, so they are not taken.
    let mut earlier = store;
    let mut manifest = earlier.manifest();
    manifest["company"]["books_from"] = json!("2024-04-01");
    earlier.set_manifest(&manifest);
    let book = load_book(&open(&earlier).unwrap(), "Invented").unwrap();
    assert_eq!(
        book.opening_stock,
        OpeningStock::Unknown(OpeningStockUnknown::NotAtBooksStart)
    );

    // And with no stock-items part at all.
    let mut manifest = earlier.manifest();
    manifest["company"]["books_from"] = json!("2025-04-01");
    manifest["parts"]
        .as_array_mut()
        .unwrap()
        .retain(|part| part["kind"] != "stock_items");
    earlier.set_manifest(&manifest);
    let book = load_book(&open(&earlier).unwrap(), "Invented").unwrap();
    assert_eq!(
        book.opening_stock,
        OpeningStock::Unknown(OpeningStockUnknown::NotRead)
    );
}

/// #1505: `load_book` reads the closing stock `financial_statements` adds from the Stock Summary
/// part dated the trial balance's last day, for integrated inventory only.
#[test]
fn a_read_with_integrated_inventory_carries_its_closing_stock() {
    use bridge_tax_audit::book::{load_book, ClosingStock, ClosingStockUnknown};
    let plain = load_book(&open(&MemoryStore::synthetic()).unwrap(), "Invented").unwrap();
    assert_eq!(plain.closing_stock, ClosingStock::NotApplicable);

    let mut store = MemoryStore::synthetic();
    let company = String::from_utf8(store.blobs["parts/company_object.xml"].clone()).unwrap();
    let integrated = company.replacen(">No</ISINTEGRATED>", ">Yes</ISINTEGRATED>", 1);
    assert_ne!(integrated, company);
    replace_part(
        &mut store,
        "company",
        "parts/company_object.xml",
        integrated.into_bytes(),
    );
    // The synthetic Stock Summary is dated 31 March 2026, the trial balance's last day: its four
    // closing values (-4750.00, 750.00, 1200.00, -3000.00) sum to 5800.00 Dr.
    let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
    assert_eq!(book.closing_stock, ClosingStock::Valued(580_000));

    // Dated another day, it is not the period end's.
    let mut manifest = store.manifest();
    part_mut(&mut manifest, "stock-summary-close")["as_of"] = json!("2025-09-30");
    store.set_manifest(&manifest);
    let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
    assert_eq!(
        book.closing_stock,
        ClosingStock::Unknown(ClosingStockUnknown::NoSummaryAtPeriodEnd)
    );

    // And with no Stock Summary part at all.
    manifest["parts"]
        .as_array_mut()
        .unwrap()
        .retain(|part| part["kind"] != "stock_summary");
    store.set_manifest(&manifest);
    let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
    assert_eq!(
        book.closing_stock,
        ClosingStock::Unknown(ClosingStockUnknown::NotRead)
    );
}

/// #1605, a declared behaviour difference from the reference: the synthetic read with its
/// company's `ISINTEGRATED` flag removed, and then emptied, gives neither stock term, because
/// whether the company keeps inventory integrated was not read. It is not read as `No`.
#[test]
fn a_read_whose_integration_flag_was_not_read_takes_no_stock_term() {
    use bridge_tax_audit::book::{
        load_book, ClosingStock, ClosingStockUnknown, OpeningStock, OpeningStockUnknown,
    };
    let tag = "<ISINTEGRATED TYPE=\"Logical\">No</ISINTEGRATED>";
    let synthetic = MemoryStore::synthetic();
    let company = String::from_utf8(synthetic.blobs["parts/company_object.xml"].clone()).unwrap();
    assert_eq!(company.matches(tag).count(), 1);
    for edited in [
        company.replacen(tag, "", 1),
        company.replacen(tag, "<ISINTEGRATED TYPE=\"Logical\"></ISINTEGRATED>", 1),
    ] {
        assert!(!edited.contains(">No</ISINTEGRATED>"));
        let mut store = MemoryStore::synthetic();
        replace_part(
            &mut store,
            "company",
            "parts/company_object.xml",
            edited.into_bytes(),
        );
        let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
        assert_eq!(
            book.opening_stock,
            OpeningStock::Unknown(OpeningStockUnknown::IntegrationNotRead)
        );
        assert_eq!(
            book.closing_stock,
            ClosingStock::Unknown(ClosingStockUnknown::IntegrationNotRead)
        );
    }
}

/// #681, read format 1.2: a read whose vouchers parts all say they asked for bill allocations
/// carries them, a voucher with none included; a read that does not say so is not read as one
/// whose vouchers have none, and neither is a read that asked in one part only. A row that does
/// not read leaves the allocations unreadable and the rest of the book as it was.
#[test]
fn a_read_carries_bill_allocations_only_when_every_vouchers_part_asked_for_them() {
    use bridge_tax_audit::book::{load_book, Bill, BillAllocations, BillRowFault};
    let mut store = MemoryStore::synthetic();
    let ask = |store: &mut MemoryStore, ids: &[&str]| {
        let mut manifest = store.manifest();
        for id in ids {
            part_mut(&mut manifest, id)["bill_allocations"] = json!(true);
        }
        store.set_manifest(&manifest);
    };
    let bills = |store: &MemoryStore| {
        load_book(&open(store).unwrap(), "Invented")
            .unwrap()
            .bill_allocations
    };
    assert_eq!(bills(&store), BillAllocations::NotRead);
    ask(&mut store, &["vouchers-2025-04-01"]);
    assert_eq!(bills(&store), BillAllocations::NotRead);
    ask(&mut store, &["vouchers-2025-10-01"]);
    assert_eq!(bills(&store), BillAllocations::Read(BTreeMap::new()));

    let first = "<AMOUNT TYPE=\"Amount\">-42000.00</AMOUNT>";
    let with_row = |row: &str| {
        let part = String::from_utf8(store.blobs["parts/vouchers_h1.xml"].clone()).unwrap();
        assert_eq!(part.matches(first).count(), 1);
        part.replacen(first, &format!("{first}{row}"), 1)
            .into_bytes()
    };
    let typed = with_row(
        "<BILLALLOCATIONS.LIST><NAME>CS/1</NAME><BILLTYPE>New Ref</BILLTYPE>\
         <AMOUNT>-42000.00</AMOUNT></BILLALLOCATIONS.LIST>",
    );
    let untyped =
        with_row("<BILLALLOCATIONS.LIST><AMOUNT>-42000.00</AMOUNT></BILLALLOCATIONS.LIST>");
    replace_part(
        &mut store,
        "vouchers-2025-04-01",
        "parts/vouchers_h1.xml",
        typed,
    );
    let BillAllocations::Read(found) = bills(&store) else {
        panic!("the allocations did not read");
    };
    let row = &found["6f1c2a3e-8b4d-4c5e-9a7f-0d1e2f3a4b5c-00000001"];
    assert_eq!(found.len(), 1);
    assert_eq!(
        (row[0].ledger.as_str(), &row[0].bill, row[0].amount_paise),
        ("Cash", &Bill::NewRef("CS/1".to_string()), 4_200_000)
    );

    let plain = load_book(&open(&MemoryStore::synthetic()).unwrap(), "Invented").unwrap();
    replace_part(
        &mut store,
        "vouchers-2025-04-01",
        "parts/vouchers_h1.xml",
        untyped,
    );
    let book = load_book(&open(&store).unwrap(), "Invented").unwrap();
    let BillAllocations::Unreadable(refusal) = &book.bill_allocations else {
        panic!("an untyped row with an amount was read");
    };
    assert_eq!(refusal.fault, BillRowFault::Untyped);
    assert_eq!(refusal.part, "vouchers-2025-04-01");
    let lines = |book: &bridge_tax_audit::book::Book| -> Vec<(String, Vec<(String, i64)>)> {
        book.vouchers
            .iter()
            .map(|v| {
                let lines = v.lines.iter().map(|l| (l.ledger.clone(), l.amount_paise));
                (v.guid.clone(), lines.collect())
            })
            .collect()
    };
    assert_eq!(lines(&book), lines(&plain));
}

/// The flag is true or false, and only a vouchers part carries it.
#[test]
fn a_bill_allocations_flag_that_is_not_a_vouchers_boolean_is_refused() {
    for (id, value) in [
        ("vouchers-2025-04-01", json!("yes")),
        ("vouchers-2025-04-01", Value::Null),
        ("ledgers", json!(true)),
    ] {
        let mut store = MemoryStore::synthetic();
        let mut manifest = store.manifest();
        part_mut(&mut manifest, id)["bill_allocations"] = value;
        store.set_manifest(&manifest);
        assert_eq!(code(open(&store)), "C1-schema", "{id}");
    }
}
