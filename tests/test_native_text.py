import unittest
from pathlib import Path
from native_text import contains_text, find_text, find_sparse_text

def row(text,line='1'):
    return {'text':text,'block_num':'1','par_num':'1','line_num':line}
class TextTargets(unittest.TestCase):
    def test_numeric_percent_spacing_is_optional_for_visible_text(self):
        self.assertTrue(contains_text('Brightness 80%', '80 %'))
        self.assertTrue(contains_text('Device brightness 80 %', '80%'))
        self.assertFalse(contains_text('Brightness 81%', '80 %'))
        self.assertFalse(contains_text('Brightness 80 ms', '80 %'))
        self.assertFalse(contains_text('Hardware read verified', 'Hardware readverified'))

    def test_visible_camera_menu_target_survives_full_page_ocr_segmentation(self):
        image=Path(__file__).parent/'fixtures/ui-camera-mode-menu.png'
        found=find_sparse_text(image,'Manual Mode')
        self.assertIsNotNone(found,'Visible popup item was missed by full-page OCR')
        self.assertEqual(''.join(r['text'] for r in found),'ManualMode')
        left=min(int(r['left']) for r in found)
        top=min(int(r['top']) for r in found)
        self.assertTrue(990<=left<=1020 and 490<=top<=520,(left,top))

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
