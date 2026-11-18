"""bundler: Japanese text into a sentence bundle of the app, with furigana and links to JMdict.

A model reads each sentence in katakana, the dictionary checks the reading, a second model reads
again the sentences whose reading fails, and the reading picks the words of the sentence from
Sudachi's lattice. `README.md` gives the stages.
"""
