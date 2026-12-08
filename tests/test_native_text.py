import unittest
from native_text import find_text

def row(text,line='1'):
    return {'text':text,'block_num':'1','par_num':'1','line_num':line}
class TextTargets(unittest.TestCase):
    def test_explicit_case_insensitive_off_still_requires_exact_word(self):
        rows=[row('off')]
        self.assertEqual(find_text(rows,'Off',ignore_case=True),rows)
        self.assertIsNone(find_text([row('offset')],'Off',ignore_case=True))
        self.assertIsNone(find_text(rows,'Off'))
    def test_split_and_ci_merged_button_words_match(self):
        split=[row('Save'),row('edited'),row('copy')]
        merged=[row(' Saveeditedcopy')]
        self.assertEqual(find_text(split,'Save edited copy'),split)
        self.assertEqual(find_text(merged,'Save edited copy'),merged)
    def test_target_must_be_exact_and_on_one_line(self):
        self.assertIsNone(find_text([row('Save'),row('editedcopy','2')],'Save edited copy'))
        self.assertIsNone(find_text([row('Saveeditedcopyelse')],'Save edited copy'))
        self.assertIsNone(find_text([row('saveeditedcopy')],'Save edited copy'))
if __name__=='__main__':unittest.main()
