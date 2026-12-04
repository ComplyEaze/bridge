- A refusal of a Credit Note or Debit Note, or of a Sales voucher that names `original_invoice`,
  now says in `remediation` what the rule is and what to ask the user, and a note whose
  customer has a GSTIN in force on its date is refused as `note_registered_customer_not_supported`,
  because no note to a registered customer has been checked against Tally (#2346).
