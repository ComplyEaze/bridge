- When `verify_import` or `post_import` refuses a saved batch because the open company is not the
  one the batch was built for (`company_identity_mismatch`), the refusal now lists what differs in
  `company_differs`: `name`, `guid`, `company_number` or `books_from`. Its `cause` says whether an
  attempt to post the batch is on record, or that the batch holds no record of its company, in
  which case there is nothing to list. What to do next is in `remediation` from `verify_import` and
  in `next_step` from `post_import`, and for a batch with an attempt on record it never says to
  build the batch again. A `post_import` refusal after an attempt keeps its own message, which
  sends the batch to `verify_import`, and has no `next_step`. A response limit under 4,096 bytes
  leaves out `company_differs`, `cause` and the next step (#2776).
