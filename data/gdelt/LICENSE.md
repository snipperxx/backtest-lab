# Permission for the GDELT data in this folder

**Source:** The GDELT Project, GDELT 2.0 Event Database, 15-minute export
files from https://data.gdeltproject.org/gdeltv2/.

**Grant.** The GDELT Project's terms (https://www.gdeltproject.org/about.html,
section "Terms of Use") make all GDELT datasets available for unlimited and
unrestricted use for any academic, commercial or governmental purpose without
fee, and allow them to be redistributed, rehosted, republished and mirrored in
any form, on the condition that any use or redistribution includes a citation
to the GDELT Project and a link to its website.

**Citation:** The GDELT Project, https://www.gdeltproject.org/.

**Changes made:** the files here are a filtered extract built by
`tools/fetch_gdelt.py`: root events with at least 3 sources, sorted into six
CAMEO sectors, 15-minute counts and the 5 most-mentioned events per sector and
hour. Event ids, full article URLs and the tone score are left out; the source
is given by its domain only. No article text is included.

The MIT licence at the repository root covers the code only, not this data.
