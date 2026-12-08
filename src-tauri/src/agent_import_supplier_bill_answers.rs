//! Answers to the supplier-bill month read (#628), DERIVED, not Tally's bytes.
//!
//! The lab's answer to row 628-C0b R1 (`c0b/answers/ans-r1-narrow-dec.xml` on the branch
//! `lab/628-c0-c0b-answers`, BRIDGE GST LEDGER LAB, December 2025, TallyPrime 7.2 Silver) is not
//! committed: it carries a fifteen-digit `VOUCHERKEY` on every row, which this repository's
//! privacy rule keeps out of added lines. Each answer here is written in that answer's shape, from
//! its envelope and in its element order, with each row's values as the capture holds them, except:
//! - every GUID is the test's company GUID with the row's own suffix, never the lab book's;
//! - each row keeps only the elements the parse reads (no `VOUCHERKEY`, no numbering or view
//!   elements), and each bill allocation only `BILLDATE`, `NAME`, `BILLTYPE` and `AMOUNT`;
//! - `ALTERID` is written equal to `MASTERID` (the capture's are one apart from K3 on, the cancel
//!   having moved the AlterID), and both are the GUID suffix, as the capture's `MASTERID` is;
//! - a test may add rows of its own, each said where it is made.

/// One ledger entry of a row, as the capture's `ALLLEDGERENTRIES.LIST` holds it.
#[derive(Clone)]
pub(in crate::agent) struct Leg {
    pub(in crate::agent) ledger: &'static str,
    pub(in crate::agent) positive: bool,
    pub(in crate::agent) amount: &'static str,
    /// `BILLDATE`, `NAME` and `BILLTYPE` of the leg's one bill allocation.
    pub(in crate::agent) bill: Option<(&'static str, &'static str, &'static str)>,
}

/// The class a row's voucher type answers, with its type's GUID suffix as the capture holds it.
#[derive(Clone, Copy)]
pub(in crate::agent) enum Kind {
    Purchase,
    Journal,
    Payment,
}

/// One voucher of an answer.
#[derive(Clone)]
pub(in crate::agent) struct BillRow {
    /// The suffix of the voucher's GUID after the company's.
    pub(in crate::agent) serial: u32,
    pub(in crate::agent) date: &'static str,
    pub(in crate::agent) reference_date: &'static str,
    pub(in crate::agent) gstin: &'static str,
    pub(in crate::agent) kind: Kind,
    pub(in crate::agent) party: &'static str,
    pub(in crate::agent) number: &'static str,
    pub(in crate::agent) reference: &'static str,
    pub(in crate::agent) optional: bool,
    pub(in crate::agent) cancelled: bool,
    pub(in crate::agent) legs: Vec<Leg>,
}

/// The supplier's three legs of a Purchase of 11,800.00 (`Purchase - Goods` 10,000.00 and 900.00
/// of each tax), its bill allocation as `bill` gives it.
fn purchase_legs(bill: Option<(&'static str, &'static str, &'static str)>) -> Vec<Leg> {
    let leg = |ledger, positive, amount| Leg {
        ledger,
        positive,
        amount,
        bill: None,
    };
    vec![
        Leg {
            ledger: "SYN GS1 Supplier B",
            positive: false,
            amount: "11800.00",
            bill,
        },
        leg("Purchase - Goods", true, "-10000.00"),
        leg("Input CGST", true, "-900.00"),
        leg("Input SGST", true, "-900.00"),
    ]
}

/// The six vouchers of December 2025 in R1's answer, in its order: C0 (No. 57, bill GS1/P/0001,
/// New Ref), K1 (No. 58, a second copy of GS1/P/0001, saved as Agst Ref), K2 (No. 60, GS1/P/0002,
/// optional), K3 (No. 59, GS1/P/0003, cancelled: no party, no GSTIN, an empty entry list), K4
/// (Journal 5, New Ref GS1/J/0004 to the supplier) and K5 (Payment 3, Agst Ref GS1/P/0001).
pub(in crate::agent) fn c0b_december_rows() -> Vec<BillRow> {
    let purchase = |serial, date, reference_date, number, reference, bill| BillRow {
        serial,
        date,
        reference_date,
        gstin: "08ZZZZZ0000Z2ZP",
        kind: Kind::Purchase,
        party: "SYN GS1 Supplier B",
        number,
        reference,
        optional: false,
        cancelled: false,
        legs: purchase_legs(bill),
    };
    vec![
        purchase(
            0x41,
            "20251202",
            "20251201",
            "57",
            "GS1/P/0001",
            Some(("20251202", "GS1/P/0001", "New Ref")),
        ),
        purchase(
            0x42,
            "20251203",
            "20251201",
            "58",
            "GS1/P/0001",
            Some(("20251202", "GS1/P/0001", "Agst Ref")),
        ),
        BillRow {
            optional: true,
            ..purchase(
                0x43,
                "20251204",
                "20251202",
                "60",
                "GS1/P/0002",
                Some(("20251204", "GS1/P/0002", "New Ref")),
            )
        },
        BillRow {
            gstin: "",
            party: "",
            cancelled: true,
            legs: Vec::new(),
            ..purchase(0x44, "20251205", "", "59", "GS1/P/0003", None)
        },
        BillRow {
            serial: 0x45,
            date: "20251206",
            reference_date: "",
            gstin: "08ZZZZZ0000Z2ZP",
            kind: Kind::Journal,
            party: "SYN GS1 Supplier B",
            number: "5",
            reference: "",
            optional: false,
            cancelled: false,
            legs: vec![
                Leg {
                    ledger: "GS1 Rent",
                    positive: true,
                    amount: "-5000.00",
                    bill: None,
                },
                Leg {
                    ledger: "Input CGST",
                    positive: true,
                    amount: "-450.00",
                    bill: None,
                },
                Leg {
                    ledger: "Input SGST",
                    positive: true,
                    amount: "-450.00",
                    bill: None,
                },
                Leg {
                    ledger: "SYN GS1 Supplier B",
                    positive: false,
                    amount: "5900.00",
                    bill: Some(("20251206", "GS1/J/0004", "New Ref")),
                },
            ],
        },
        BillRow {
            serial: 0x46,
            date: "20251208",
            reference_date: "",
            gstin: "",
            kind: Kind::Payment,
            party: "SYN GS1 Supplier B",
            number: "3",
            reference: "",
            optional: false,
            cancelled: false,
            legs: vec![
                Leg {
                    ledger: "SYN GS1 Supplier B",
                    positive: true,
                    amount: "-11800.00",
                    bill: Some(("20251202", "GS1/P/0001", "Agst Ref")),
                },
                Leg {
                    ledger: "Cash",
                    positive: false,
                    amount: "11800.00",
                    bill: None,
                },
            ],
        },
    ]
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "Yes"
    } else {
        "No"
    }
}

/// One row as R1's answer writes it, under `company_guid`.
pub(in crate::agent) fn row_xml(company_guid: &str, row: &BillRow) -> String {
    let (type_name, type_suffix, view) = match row.kind {
        Kind::Purchase => ("Purchase", 0x2e, "Invoice Voucher View"),
        Kind::Journal => ("Journal", 0x26, "Accounting Voucher View"),
        Kind::Payment => ("Payment", 0x22, "Accounting Voucher View"),
    };
    let guid = format!("{company_guid}-{:08x}", row.serial);
    let classes = [
        ("SALES", false),
        ("PURCHASE", matches!(row.kind, Kind::Purchase)),
        ("PAYMENT", matches!(row.kind, Kind::Payment)),
        ("RECEIPT", false),
        ("CONTRA", false),
        ("JOURNAL", matches!(row.kind, Kind::Journal)),
        ("DEBITNOTE", false),
        ("CREDITNOTE", false),
    ]
    .iter()
    .map(|(class, yes)| {
        format!(
            "     <BRIDGEVCHIS{class} TYPE=\"Logical\">{}</BRIDGEVCHIS{class}>\n",
            yes_no(*yes)
        )
    })
    .collect::<String>();
    let legs = if row.legs.is_empty() {
        "     <ALLLEDGERENTRIES.LIST>     </ALLLEDGERENTRIES.LIST>\n".to_string()
    } else {
        row.legs.iter().map(leg_xml).collect::<String>()
    };
    format!(
        "    <VOUCHER REMOTEID=\"{guid}\" VCHTYPE=\"{type_name}\" OBJVIEW=\"{view}\">\n\
     <DATE TYPE=\"Date\">{}</DATE>\n\
     <REFERENCEDATE TYPE=\"Date\">{}</REFERENCEDATE>\n\
     <GUID>{guid}</GUID>\n\
     <NARRATION TYPE=\"String\"></NARRATION>\n\
     <PARTYGSTIN TYPE=\"String\">{}</PARTYGSTIN>\n\
     <VOUCHERTYPENAME>{type_name}</VOUCHERTYPENAME>\n\
     <PARTYLEDGERNAME TYPE=\"String\">{}</PARTYLEDGERNAME>\n\
     <VOUCHERNUMBER>{}</VOUCHERNUMBER>\n\
     <REFERENCE TYPE=\"String\">{}</REFERENCE>\n\
     <ISOPTIONAL TYPE=\"Logical\">{}</ISOPTIONAL>\n\
     <ISCANCELLED TYPE=\"Logical\">{}</ISCANCELLED>\n\
     <ISPOSTDATED TYPE=\"Logical\">No</ISPOSTDATED>\n\
     <ISINVOICE>{}</ISINVOICE>\n\
     <ALTERID TYPE=\"Number\"> {}</ALTERID>\n\
     <MASTERID TYPE=\"Number\"> {}</MASTERID>\n\
     <BRIDGEVCHTYPEGUID TYPE=\"String\">{company_guid}-{type_suffix:08x}</BRIDGEVCHTYPEGUID>\n\
     <BRIDGEVCHRESERVEDNAME TYPE=\"String\">{type_name}</BRIDGEVCHRESERVEDNAME>\n\
{classes}{legs}    </VOUCHER>\n",
        row.date,
        row.reference_date,
        row.gstin,
        row.party,
        row.number,
        row.reference,
        yes_no(row.optional),
        yes_no(row.cancelled),
        yes_no(matches!(row.kind, Kind::Purchase)),
        row.serial,
        row.serial,
    )
}

fn leg_xml(leg: &Leg) -> String {
    let bill = match leg.bill {
        Some((date, name, kind)) => format!(
            "      <BILLALLOCATIONS.LIST>\n\
       <BILLDATE TYPE=\"Date\">{date}</BILLDATE>\n\
       <NAME>{name}</NAME>\n\
       <BILLTYPE>{kind}</BILLTYPE>\n\
       <AMOUNT>{}</AMOUNT>\n\
      </BILLALLOCATIONS.LIST>\n",
            leg.amount
        ),
        None => "      <BILLALLOCATIONS.LIST>      </BILLALLOCATIONS.LIST>\n".to_string(),
    };
    format!(
        "     <ALLLEDGERENTRIES.LIST>\n\
      <LEDGERNAME TYPE=\"String\">{}</LEDGERNAME>\n\
      <ISDEEMEDPOSITIVE TYPE=\"Logical\">{}</ISDEEMEDPOSITIVE>\n\
      <AMOUNT TYPE=\"Amount\">{}</AMOUNT>\n\
{bill}     </ALLLEDGERENTRIES.LIST>\n",
        leg.ledger,
        yes_no(leg.positive),
        leg.amount,
    )
}

/// An answer holding `rows`, in R1's envelope (its counts of masters as the lab book's).
pub(in crate::agent) fn answer_of(company_guid: &str, rows: &[BillRow]) -> String {
    let rows = rows
        .iter()
        .map(|row| row_xml(company_guid, row))
        .collect::<String>();
    format!(
        "<ENVELOPE>\n <HEADER>\n  <VERSION>1</VERSION>\n  <STATUS>1</STATUS>\n </HEADER>\n <BODY>\n  <DESC>\n   <CMPINFO>\n    <COMPANY>0</COMPANY>\n    <GROUP>0</GROUP>\n    <LEDGER>28</LEDGER>\n    <CURRENCY>6</CURRENCY>\n    <TAXUNIT>7</TAXUNIT>\n    <VOUCHERNUMBERSERIES>8</VOUCHERNUMBERSERIES>\n    <VOUCHER>10</VOUCHER>\n   </CMPINFO>\n  </DESC>\n  <DATA>\n   <COLLECTION ISCMPDEPTYPE=\"Yes\" CMPLOCUS=\"4\" CMPDEPTYPE=\"64\">\n{rows}   </COLLECTION>\n  </DATA>\n </BODY>\n</ENVELOPE>\n"
    )
}

/// The text of the one `<{tag}>` element directly in `block`, attributes skipped.
fn element<'a>(block: &'a str, tag: &str) -> &'a str {
    let open = block
        .find(&format!("<{tag}"))
        .unwrap_or_else(|| panic!("{tag}"));
    let from = open + block[open..].find('>').unwrap() + 1;
    &block[from..from + block[from..].find(&format!("</{tag}>")).unwrap()]
}

/// DERIVED: the supplier-bill answer of a month whose number read (as served to the test, its
/// class compute turned to the Purchase class) is `number_xml`. Each Purchase-class voucher the
/// number read returns is a row here, with its GUID, date, number and cancelled flag, of another
/// supplier (`BRIDGE Other Supplier`, no bill): the number read's own book, read wider. A month
/// whose number read holds no Purchase gives an answer with no row. Rows are leaked for the test's
/// life, as `BillRow` holds static text.
pub(in crate::agent) fn mirroring(company_guid: &str, number_xml: &str) -> String {
    let mut rows = Vec::new();
    for block in number_xml.split("<VOUCHER ").skip(1) {
        let block = &block[..block.find("</VOUCHER>").expect("a whole voucher")];
        match element(block, "BRIDGEVCHISPURCHASE") {
            "Yes" => {}
            "No" => continue,
            other => panic!("class {other}"),
        }
        let guid = element(block, "GUID").trim();
        let serial = guid
            .strip_prefix(&format!("{company_guid}-"))
            .and_then(|suffix| u32::from_str_radix(suffix, 16).ok())
            .unwrap_or_else(|| panic!("{guid}"));
        let leak =
            |text: &str| -> &'static str { Box::leak(text.trim().to_string().into_boxed_str()) };
        rows.push(BillRow {
            serial,
            date: leak(element(block, "DATE")),
            reference_date: "",
            gstin: "08ZZZZZ0000Z4ZN",
            kind: Kind::Purchase,
            party: "BRIDGE Other Supplier",
            number: leak(element(block, "VOUCHERNUMBER")),
            reference: "",
            optional: false,
            cancelled: element(block, "ISCANCELLED") == "Yes",
            legs: vec![Leg {
                ledger: "BRIDGE Other Supplier",
                positive: false,
                amount: "100.00",
                bill: None,
            }],
        });
    }
    answer_of(company_guid, &rows)
}

/// The lab's answer to the ledger-scoped read with the window field list (`t04`, Lab Party P1 for
/// a year of BRIDGE BILLTRAIL LAB, TallyPrime 7.2 Silver, 28 Oct 2026), as captured: the request
/// a Purchase's supplier-ledger month read sends (#1356, #628), and its answer, decoded.
pub(in crate::agent) fn captured_ledger_answer() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/ledger-filtered-allocations/billtrail-ledger-p1-fy-entries.answer.utf16le.xml"
    );
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&units).expect("the capture is UTF-16LE")
}

/// DERIVED: an answer to the supplier-ledger month read holding `rows`, in the capture's
/// envelope ([`captured_ledger_answer`], its collection's rows replaced). Each row is written as
/// [`row_xml`] writes it, less what the ledger read's field list does not carry, as the capture
/// shows: no `REFERENCEDATE` and none of the class computes.
pub(in crate::agent) fn ledger_answer_of(company_guid: &str, rows: &[BillRow]) -> String {
    let capture = captured_ledger_answer();
    let open = capture
        .find("<COLLECTION>")
        .expect("the capture's collection")
        + "<COLLECTION>".len();
    let close = capture
        .find("</COLLECTION>")
        .expect("the capture's collection");
    let rows = rows
        .iter()
        .map(|row| {
            row_xml(company_guid, row)
                .lines()
                .filter(|line| !line.contains("REFERENCEDATE") && !line.contains("<BRIDGEVCH"))
                .map(|line| format!("{line}\n"))
                .collect::<String>()
        })
        .collect::<String>();
    format!("{}\n{rows}   {}", &capture[..open], &capture[close..])
}

/// R1's December under `company_guid`.
pub(in crate::agent) fn c0b_december(company_guid: &str) -> String {
    answer_of(company_guid, &c0b_december_rows())
}

/// DERIVED: `number_xml`, a number read's answer, with `count` vouchers more in its collection,
/// dated `date`, each with only the elements the number reads parse (in the order of the pilot
/// lab's captured rows) and its class compute `tag` answered: `Yes` for the first `purchases`
/// (type `SYN Purchase`), `No` for the rest (type `SYN Journal`). Each GUID is `company_guid` with
/// a serial from 0x10000 on, and each number `SYN/` and the serial, so none is an invoice's.
pub(in crate::agent) fn with_vouchers(
    number_xml: &str,
    (company_guid, tag, date): (&str, &str, &str),
    count: usize,
    purchases: usize,
) -> String {
    let rows = (0..count)
        .map(|index| {
            let guid = format!("{company_guid}-{:08x}", 0x10000 + index);
            let (type_name, class) = if index < purchases {
                ("SYN Purchase", "Yes")
            } else {
                ("SYN Journal", "No")
            };
            format!(
                "<VOUCHER REMOTEID=\"{guid}\" VCHTYPE=\"{type_name}\" OBJVIEW=\"Accounting Voucher View\">\
<DATE TYPE=\"Date\">{date}</DATE><GUID>{guid}</GUID><VOUCHERTYPENAME>{type_name}</VOUCHERTYPENAME>\
<VOUCHERNUMBER>SYN/{index}</VOUCHERNUMBER><ISCANCELLED TYPE=\"Logical\">No</ISCANCELLED>\
<{tag} TYPE=\"Logical\">{class}</{tag}></VOUCHER>"
            )
        })
        .collect::<String>();
    assert_eq!(number_xml.matches("</COLLECTION>").count(), 1);
    number_xml.replacen("</COLLECTION>", &format!("{rows}</COLLECTION>"), 1)
}
