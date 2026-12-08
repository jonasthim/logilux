"""Exact OCR targets, allowing whitespace segmentation differences."""


def find_text(rows, text):
    needle = ''.join(text.split())
    if not needle:
        return None
    for start, first in enumerate(rows):
        line = (first['block_num'], first['par_num'], first['line_num'])
        combined = ''
        group = []
        for row in rows[start:start + 16]:
            if (row['block_num'], row['par_num'], row['line_num']) != line:
                break
            combined += ''.join(row['text'].split())
            group.append(row)
            if combined == needle:
                return group
            if not needle.startswith(combined):
                break
    return None
