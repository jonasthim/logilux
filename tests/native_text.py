"""Exact OCR targets, allowing whitespace segmentation differences."""


import re


def contains_text(actual, expected):
    """Treat a numeric percentage as the same value with or without a space."""
    def normalize(value):
        return re.sub(r"(?<=\d)\s+(?=%)", "", value.casefold())

    return normalize(expected) in normalize(actual)


def find_text(rows, text, *, ignore_case=False):
    needle = ''.join(text.split())
    if ignore_case:
        needle = needle.casefold()
    if not needle:
        return None
    for start, first in enumerate(rows):
        line = (first['block_num'], first['par_num'], first['line_num'])
        combined = ''
        group = []
        for row in rows[start:start + 16]:
            if (row['block_num'], row['par_num'], row['line_num']) != line:
                break
            word = ''.join(row['text'].split())
            combined += word.casefold() if ignore_case else word
            group.append(row)
            if combined == needle:
                return group
            if not needle.startswith(combined):
                break
    return None


def find_sparse_text(image, text, *, ignore_case=False):
    """Find exact popup text when full-page segmentation merges overlapping rows."""
    import csv
    import io
    import subprocess
    tsv=subprocess.check_output(
        ['tesseract',str(image),'stdout','--psm','11','-c',
         'tessedit_create_tsv=1','-c','tessedit_create_txt=0'],
        stderr=subprocess.DEVNULL,text=True,timeout=10)
    rows=[row for row in csv.DictReader(io.StringIO(tsv),delimiter='\t') if row['text'].strip()]
    return find_text(rows,text,ignore_case=ignore_case)
