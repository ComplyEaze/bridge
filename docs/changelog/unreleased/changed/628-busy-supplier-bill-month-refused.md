- A GST Purchase, still built only in tests and not offered to callers, now counts each month of
  the supplier bill's financial year before reading it, from that month's number read. A month
  predicted past the read budget, at an assumed 16 KiB per voucher (about 1,000 vouchers of any
  type, a figure from one small lab book), is refused as `purchase_supplier_bills_not_checked`
  without its read being sent, at the build and again at the post; the detail names the month,
  the count and the predicted size. A month whose count cannot be read is refused the same way,
  naming why. At the post, these refusals and one for a month too large or too slow to read
  carry the same detail as the build's (#628).
