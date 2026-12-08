- When a batch post lands in part with exactly one voucher refused, the post's own readback now
  reads that voucher as `tally_reported_not_created` instead of `sent_not_attributed` with the
  count. Its next step says to check in Tally that it is not in the book before posting it again. It does so only when Tally's answer created all the
  others and reported that one as its only exception, the company's voucher mark moved by exactly
  the number created, its master mark was read unmoved, every other voucher is found exactly once
  with no difference and that one is not, and it differs from each voucher found in more than a ledger name's spelling. A
  later `verify_import` never names it. Tested on the answers captured in three synthetic lab
  posts, the refused voucher sent first, second and last, read through the test company; the
  rule itself has not run against Tally (#1108).
