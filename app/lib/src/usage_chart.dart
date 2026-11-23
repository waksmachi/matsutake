import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'explain.dart';
import 'heatmap.dart';
import 'rust/api.dart';

/// The days that the chart of Explain's usage shows, today the last.
const usageDays = 30;

/// What the chart shows of each day.
enum _Measure { requests, cost }

/// The usage of Explain over the last [usageDays] days, from its log: the totals, then a bar for
/// each day, of its requests or of what they cost, as the toggle chooses. A bar's tooltip gives
/// its date, its requests, and their cost.
class UsageChart extends StatefulWidget {
  const UsageChart({super.key, required this.days});

  final ExplainDays days;

  @override
  State<UsageChart> createState() => _UsageChartState();
}

class _UsageChartState extends State<UsageChart> {
  _Measure _measure = _Measure.cost;

  static const double _height = 72;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final days = widget.days;
    final requests = days.requests.fold(0, (sum, n) => sum + n);
    final cost = days.costs.fold(0.0, (sum, c) => sum + c);
    final values = [
      for (var i = 0; i < days.requests.length; i++)
        _measure == _Measure.requests
            ? days.requests[i].toDouble()
            : days.costs[i],
    ];
    final most = values.fold(0.0, math.max);
    final muted = theme.textTheme.bodySmall?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                '$usageDays days: ${_requests(requests)} · ${formatCost(cost)}',
                style: theme.textTheme.bodyMedium,
              ),
            ),
            SegmentedButton<_Measure>(
              showSelectedIcon: false,
              style: const ButtonStyle(visualDensity: VisualDensity.compact),
              segments: const [
                ButtonSegment(
                  value: _Measure.requests,
                  label: Text('Requests'),
                ),
                ButtonSegment(value: _Measure.cost, label: Text('Cost')),
              ],
              selected: {_measure},
              onSelectionChanged: (selected) =>
                  setState(() => _measure = selected.single),
            ),
          ],
        ),
        const SizedBox(height: 12),
        SizedBox(
          height: _height,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              for (var i = 0; i < values.length; i++)
                Expanded(
                  child: Tooltip(
                    message:
                        '${shortDate(dayDate((days.firstDay + i).toInt()))} · '
                        '${_requests(days.requests[i])} · '
                        '${formatCost(days.costs[i])}',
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
            Text(shortDate(dayDate(days.firstDay.toInt())), style: muted),
            const Spacer(),
            Text('Today', style: muted),
          ],
        ),
      ],
    );
  }
}

String _requests(int n) => n == 1 ? '1 request' : '$n requests';
