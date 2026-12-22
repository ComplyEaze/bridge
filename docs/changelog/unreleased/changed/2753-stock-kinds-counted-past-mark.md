- `masters` counts the stock groups or stock items of a book whose master-alteration mark is past
  the size limit (1,160 for stock groups, 489 for stock items) instead of refusing it on the mark.
  It sends one counting request for each 4,000 AlterIDs, then reads the whole list when the count
  is at most the same number. A larger count is refused as `masters_too_large`, and its `size` now
  carries `counted_items` and `limit_items`. A list with any other number of rows than were counted
  is refused as `masters_bound_premise_violated`. A mark above 400,000, and a book past the size
  limit that holds none of that kind, are refused as `masters_census_refused`. The other kinds are
  refused on the mark as before. PARTIAL: tested on captured answers, cut, joined or
  repeated where no capture has the size needed; the counted read has not been run against a live
  book (part of #2753).
