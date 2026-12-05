- A GST Purchase, still built only in tests and not offered to callers, now refuses a busy month
  before reading it: when a month of the supplier bill's financial year holds too many vouchers
  to check in one read, the Purchase is refused as `purchase_supplier_bills_not_checked` without
  that month's read being sent, at the build and again at the post. The detail names the month,
  the voucher count and the predicted size. At the post, this refusal and one for a month too
  large or too slow to read now carry the same detail as the build's (#628).
