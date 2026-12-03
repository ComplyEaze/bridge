- With posting on, `build_import_xml` and `post_import` now take a sales Credit Note or Debit Note,
  one per batch, against a Sales invoice of the same financial year that is live in the book
  (`invoice.original_invoice`), for a customer with no GSTIN in force, into a note type numbered
  Manual with duplicates prevented. No note has yet been posted end to end on a lab book.
  **Downgrade:** once a note is saved, do not install 0.8.0 or an older release on this computer:
  it can refuse this computer's import journal, and then every import and verification stops
  there. To recover, install this release or a later one again. Do not edit the journal by hand
  (#2346).
