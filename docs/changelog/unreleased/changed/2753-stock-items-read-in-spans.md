- `masters` reads a book with more than 489 stock items instead of refusing it: the items are counted
  first, then read in AlterID spans of at most 489 items each, up to 100 spans, and returned as one
  list only when they are exactly the items counted. Anything else refuses the whole read as
  `masters_bound_premise_violated`, and items that need more spans are refused as
  `masters_census_refused` with the cause `stock_item_span_too_many_reads`. PARTIAL: tested on
  repeated captured rows; the span request was sent by a lab script to one synthetic book of two
  items, and Bridge has not run it against a live book (part of #2753).
