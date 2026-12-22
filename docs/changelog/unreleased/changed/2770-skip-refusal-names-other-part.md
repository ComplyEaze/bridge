- A build or post refused with `skip_row_already_posted` now gives the company number and
  book start of the batch holding the row (`blocking_batch_company`), and its next step says
  so when they differ from the company being worked on: the two parts of a company split by
  year share a GUID. What is refused has not changed (#2770).
