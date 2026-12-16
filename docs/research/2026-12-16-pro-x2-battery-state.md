# PRO X 2 battery readings and completed charge

The 0.64.0 Gear preview displayed the headset percentages returned by the
service, including 24% and 52% in separate private desktop sessions. A
follow-up used an instrumented local service to compare raw battery replies
with its decoded response. Eight reads across two private service instances
returned feature `0x0104` version 2 with three data bytes. The two percentage
bytes were both 33 and the status byte was 0 on all eight reads. The service
reported 33% with charging inactive. No headset settings were written and
no capture was opened. A later check with the uninstrumented candidate
returned 32% and charging inactive on all three reads. The earlier variation
was not reproduced in either short run. Its cause and measurement accuracy
remain open.

The existing headset decoder treated status 3 as charging. The Centurion
reference treats status 1 and 2 as active charging and status 3 as charge
complete. The headset decoder now follows that distinction. The percentage
and the receiver connection checks stay part of the same read.
[Centurion battery reference](https://raw.githubusercontent.com/pwr-Solaar/Solaar/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/centurion.py#L194-L212).

A synthetic transport exercises the normal headset state read with status
bytes 0 through 3. The old implementation failed the completed-charge case.
The candidate reports active charging only in cases 1 and 2 and preserves
the reported percentages. A hardware test at the end of a full charging
cycle remains open.
