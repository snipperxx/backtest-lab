# Permission for the US government data in this folder

**Sources:**
- U.S. Department of the Treasury, Daily Treasury Par Yield Curve Rates,
  https://home.treasury.gov/ (yearly CSV downloads).
- U.S. Bureau of Labor Statistics, time.series flat files,
  https://download.bls.gov/pub/time.series/ (unemployment rate and CPI-U).

**Grant.** Both are works of the United States Government. Under
17 U.S.C. section 105 they are not subject to copyright in the United States
and are in the public domain; they may be used, copied and redistributed
freely. BLS states that its published data are in the public domain and asks
for the source to be cited (https://www.bls.gov/opub/copyright-information.htm).

**Citation:** U.S. Department of the Treasury; U.S. Bureau of Labor
Statistics.

**Changes made:** selected columns reshaped into `treasury_yields.csv` and
`bls_monthly.csv` by `tools/fetch_macro.py`. Values are unchanged.

The data were taken from the agencies directly, not from FRED or another
redistributor.
