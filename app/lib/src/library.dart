import 'package:flutter/material.dart';

import 'dictionary.dart';
import 'pack_dialogs.dart';

/// The library: the content packs, which give the sentences of the cards. Each opens to its
/// details, where its sentences are turned on or off. The packs scroll, and the row that makes or
/// opens a new one stays below them.
class Library extends StatelessWidget {
  const Library({super.key, required this.packs});

  final ContentPacks packs;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.symmetric(vertical: 8),
            children: [PackList(packs: packs)],
          ),
        ),
        if (packs.folders != null) NewPackTile(packs: packs),
      ],
    );
  }
}
