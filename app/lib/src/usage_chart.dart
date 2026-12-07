import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'l10n.dart';
import 'explain.dart';
import 'heatmap.dart';
import 'rust/api.dart';

/// The days that the chart of Explain's usage shows, today the last.
const usageDays = 30;

/// What Explain cost each of the last [usageDays] days, from its log: the total, then a bar for
/// each day. A bar's tooltip gives its date and its cost.
class UsageChart extends StatelessWidget {
  const UsageChart({super.key, required this.days});

  final ExplainDays days;

  static const double _height = 72;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final values = days.costs;
    final most = values.fold(0.0, math.max);
    final muted = theme.textTheme.bodySmall?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          height: _height,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              for (var i = 0; i < values.length; i++)
                Expanded(
                  child: Tooltip(
                    message:
                        '${shortDate(context.l10n, dayDate((days.firstDay + i).toInt()))} · '
                        '${formatCost(values[i])}',
                    waitDuration: const Duration(milliseconds: 200),
                    child: Container(
                      // The whole column answers the pointer, not only the bar.
                      color: Colors.transparent,
                      alignment: Alignment.bottomCenter,
                      padding: const EdgeInsets.symmetric(horizontal: 1),
                      child: Container(
                        height: values[i] == 0
                            ? 1
                            : math.max(2, _height * values[i] / most),
                        color: values[i] == 0
                            ? theme.colorScheme.outlineVariant
                            : theme.colorScheme.primary,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: 4),
        Row(
          children: [
            Text(
              shortDate(context.l10n, dayDate(days.firstDay.toInt())),
              style: muted,
            ),
            const Spacer(),
            Text(context.l10n.today, style: muted),
          ],
        ),
      ],
    );
  }
}
