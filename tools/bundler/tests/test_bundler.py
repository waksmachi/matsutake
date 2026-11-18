"""Tests of the check, the cut, the entries and the furigana, on the cases that shaped them.

They read app/assets/content.db and sources/JMnedict.xml.gz, and load in about 20 seconds.
"""
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
CONTENT = os.path.join(HERE, "..", "..", "..", "app", "assets", "content.db")
JMNEDICT = os.path.join(HERE, "..", "sources", "JMnedict.xml.gz")

from bundler import sentences  # noqa: E402

D = {}


def setUpModule():
    from bundler.dictcheck import Dictionary
    from bundler.entries import Entries
    from bundler.furigana import Furigana
    from bundler.words import Lexicon
    D["kd"] = Dictionary(CONTENT, JMNEDICT)
    D["lx"] = Lexicon(D["kd"], CONTENT)
    D["en"] = Entries(CONTENT, D["lx"])
    D["fg"] = Furigana(CONTENT)


def words(sentence, reading):
    t, ms, pieces = D["lx"].cut(sentence, reading)
    return [(sentence[L.start:L.end], L.word_id, L.how) for L in D["en"].links(t, ms, pieces)], pieces


class Check(unittest.TestCase):
    def passes(self, s, r):
        from bundler.dictcheck import check
        return check(D["kd"], s, r) is None and D["lx"].passes(s, r) is None

    def test_word_with_kana_inside(self):
        self.assertTrue(self.passes("では、後ほどご連絡します。", "デワ、ノチホドゴレンラクシマス。"))
        self.assertFalse(self.passes("では、後ほどご連絡します。", "デワ、アトホドゴレンラクシマス。"))

    def test_merge_into_a_jmdict_word(self):
        self.assertTrue(self.passes("五月二十日に会う。", "ゴガツハツカニアウ。"))
        self.assertTrue(self.passes("四月一日に行った。", "シガツツイタチニイッタ。"))

    def test_jmdict_readings_of_inflected_words(self):
        self.assertTrue(self.passes("寒い夜には、暖炉で薪を燃すのが日課だ。", "サムイヨルニワ、ダンロデマキヲモヤスノガニッカダ。"))

    def test_numbers_are_read_as_numbers(self):
        from bundler.pipeline import _D, _verdict
        _D.update(kd=D["kd"], lx=D["lx"])
        self.assertIsNone(_verdict(("7時30分だ。", "シチジサンジュップンダ。")))
        self.assertIsNone(_verdict(("２０歳です。", "ハタチデス。")))
        self.assertIsNone(_verdict(("1,000円", "イッセンエン")))
        self.assertIsNotNone(_verdict(("7時30分だ。", "シチジサンプンダ。")))
        self.assertIsNotNone(_verdict(("１０人", "イチニン")))
        self.assertIsNotNone(_verdict(("２回", "２カイ")))


class Cut(unittest.TestCase):
    def test_reading_picks_the_entry(self):
        ws, _ = words("彼が通った道。", "カレガトオッタミチ。")
        self.assertIn(("通っ", 1433030, "1 entry"), ws)                # 通る, not 通う

    def test_potential_verb(self):
        ws, _ = words("涙を隠せない。", "ナミダヲカクセナイ。")
        self.assertEqual(ws[2][:2], ("隠せ", 1170650))                 # 隠す

    def test_particles_stay_apart(self):
        ws, _ = words("彼の妻。", "カレノツマ。")
        self.assertEqual([w[0] for w in ws], ["彼", "の", "妻"])
        self.assertEqual(ws[2][2], "homograph")                        # wife, gable, my dear

    def test_auxiliaries_the_index_does_not_link(self):
        ws, _ = words("どこから来ましたか？", "ドコカラキマシタカ？")
        self.assertIn(("まし", None, "auxiliary"), ws)
        self.assertIn(("た", None, "auxiliary"), ws)

    def test_a_compound_links_its_parts(self):
        ws, _ = words("私は海外旅行に行った。", "ワタシワカイガイリョコウニイッタ。")
        self.assertIn(("海外旅行", 1772620, "1 entry"), ws)
        self.assertIn(("海外", 1201260, "part"), ws)
        self.assertIn(("旅行", 1553170, "part"), ws)

    def test_a_cut_finer_than_sudachi(self):
        ws, _ = words("木の間に家が見える。", "キノアイダニイエガミエル。")
        self.assertEqual([w[0] for w in ws][:3], ["木", "の", "間"])

    def test_counter_after_digits(self):
        ws, _ = words("列車が１０分で出ます。", "レッシャガジュップンデデマス。")
        self.assertIn("分", [w[0] for w in ws])

    def test_classical_lemma_is_not_used(self):
        ws, _ = words("良い革は何年ももつ。", "ヨイカワワナンネンモモツ。")
        self.assertEqual(ws[0][:2], ("良い", 1605820))


class Furigana(unittest.TestCase):
    def test_per_kanji_and_okurigana(self):
        s = "明日電話を待ってるよ。"
        _, pieces = words(s, "アシタデンワヲマッテルヨ。")
        self.assertEqual(D["fg"].sentence(s, pieces), "[明日|あした][電話|でん|わ]を[待|ま]ってるよ。")

    def test_spells_the_sentence(self):
        s = "１２０センチの彼の妻。"
        _, pieces = words(s, "ヒャクニジュッセンチノカレノツマ。")
        self.assertEqual(sentences.furigana_text(D["fg"].sentence(s, pieces)), s)


class Sentences(unittest.TestCase):
    def test_furigana_reading(self):
        self.assertEqual(sentences.furigana_reading("[場所|ば|しょ]とかある？"), "バショトカアル？")
        self.assertEqual(sentences.furigana_text("[場所|ば|しょ]とかある？"), "場所とかある？")

    def test_split_text(self):
        self.assertEqual(sentences.split_text("今日は。晴れ！\n明日"), ["今日は。", "晴れ！", "明日"])

    def test_caption_pieces(self):
        from bundler.adapters import caption_pieces
        self.assertEqual(caption_pieces("{\\an8}（はなこ）えっと ええ\n（太郎）わああ～！"),
                         [("えっと　ええ", [], False, "はなこ"), ("わああ～！", [], False, "太郎")])
        self.assertEqual(caption_pieces("（花子(はなこ)）\n田中(たなか)さん\n　　元気？"),
                         [("田中さん　元気？", [["田中", "たなか"]], False, "花子")])
        self.assertEqual(caption_pieces("{\\an8}（ピアノの\n静かな音色）"), [])
        self.assertEqual(caption_pieces("（はなこ）♪ 春の風は…"), [("春の風は…", [], True, "はなこ")])
        self.assertEqual(caption_pieces("“THE 名人”のような"), [("“THE 名人”のような", [], False, None)])


if __name__ == "__main__":
    unittest.main()
