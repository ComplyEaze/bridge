- `build_import_xml` and `post_import`, when refused with `skip_row_already_posted`, now give
  the company number and book start of the batch holding the row (`blocking_batch_company`),
  and the next step says so when they differ from the company being worked on, as they do for
  the two parts of a company split by year. What is refused has not changed (#2770).
