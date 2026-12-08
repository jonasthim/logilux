"""Exact OCR targets, allowing whitespace segmentation differences."""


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
