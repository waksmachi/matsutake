import 'package:flutter/material.dart';

import 'dictionary.dart';
import 'pack_dialogs.dart';

/// The library: the content packs, which give the sentences of the cards, as cards. Each opens to
/// its details, where its sentences are turned on or off. The button that makes or opens a new one
/// comes right below them, and scrolls with them.
class Library extends StatelessWidget {
  const Library({super.key, required this.packs});

  final ContentPacks packs;

  @override
  Widget build(BuildContext context) {
    return ListView(
      // As the goals start below the tabs, so the cards of both tabs line up.
      padding: const EdgeInsets.only(top: 12, bottom: 24),
      children: [
        PackList(packs: packs),
        if (packs.folders != null) ...[
          const SizedBox(height: 4),
          NewPackTile(packs: packs),
        ],
      ],
    );
  }
}
