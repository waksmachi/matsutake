import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:intl/intl.dart' show DateFormat;

import 'l10n.dart';
import 'rust/api.dart';

/// The 5 shades of the heatmap, from none (a faint square) to the most, in the theme of
/// `context`. The grids of decks use them too.
List<Color> heatShades(BuildContext context) =>
    Theme.of(context).brightness == Brightness.light
    ? ReviewHeatmap._light
    : ReviewHeatmap._dark;

/// The number of weeks of the heatmap.
const heatmapWeeks = 26;

/// The days that the heatmap asks the store for: enough to fill [heatmapWeeks] weeks.
const heatmapDays = heatmapWeeks * 7;

/// The width of the heatmap at most, from the left edge of its squares to the right, with no gap
/// after the last week: as wide as what sits above it gets.
const double heatmapMaxWidth =
    heatmapWeeks * ReviewHeatmap._week -
    (1 - ReviewHeatmap._fill) * ReviewHeatmap._week;

/// `date` as its weekday, its month, and its day, in the locale of `l10n`: Wed, Nov 18.
String shortDate(AppLocalizations l10n, DateTime date) =>
    DateFormat.MMMEd(l10n.localeName).format(date);

/// The date of the day `day`, as days since 1970-01-01, as the store numbers the user's days.
DateTime dayDate(int day) => DateTime.utc(1970).add(Duration(days: day));

/// A calendar heatmap of the reviews of the last [heatmapWeeks] weeks: a column for each week, from
/// Sunday at the top to Saturday, and a square for each day, darker for more reviews. The squares
/// are green, which sets off the vermilion of the app. A square's tooltip gives its count and its
/// date. The squares shrink to fit a narrow screen.
///
/// A thin line, in the colour of a day with no review, runs between the months, in the gaps between the squares: a staircase, since
/// a month starts within a week. Above the squares it goes on, 30° off the vertical, and the name
/// of the month stands on it, so the line underlines the name.
class ReviewHeatmap extends StatelessWidget {
  const ReviewHeatmap({super.key, required this.days});

  final ReviewDays days;

  /// The width of a week, as a square and the gap after it, at most.
  static const double _week = 16;

  /// The share of the width of a week that its square takes: an 11 px square, and a 5 px gap.
  static const double _fill = 11 / 16;

  /// The squares of a day with no review, and of the 4 steps of reviews, in the light and in the
  /// dark theme.
  static const _light = [
    Color(0xFFEDE4E1),
    Color(0xFFC3E3CF),
    Color(0xFF86C6A0),
    Color(0xFF3F9C6A),
    Color(0xFF1D6E46),
  ];
  static const _dark = [
    Color(0xFF2E2523),
    Color(0xFF1F3D2D),
    Color(0xFF2D6A48),
    Color(0xFF3F9A65),
    Color(0xFF74C996),
  ];

  static DateTime _date(int day) => DateTime.utc(1970).add(Duration(days: day));

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        // The last week has no gap after it.
        final week = constraints.maxWidth.isFinite
            ? (constraints.maxWidth / (heatmapWeeks - 1 + _fill)).clamp(
                0.0,
                _week,
              )
            : _week;
        return _grid(context, week * _fill, week - week * _fill);
      },
    );
  }

  Widget _grid(BuildContext context, double cell, double gap) {
    final theme = Theme.of(context);
    final steps = theme.brightness == Brightness.light ? _light : _dark;
    final today = days.today.toInt();
    final first = days.firstDay.toInt();
    // Sunday is 0 of a week.
    final sundayIndex = _date(today).weekday % 7;
    final start = today - sundayIndex - (heatmapWeeks - 1) * 7;
    final most = days.counts.fold<int>(0, (a, b) => a > b ? a : b);

    int count(int day) {
      final index = day - first;
      return index >= 0 && index < days.counts.length ? days.counts[index] : 0;
    }

    Color shade(int reviews) => reviews == 0
        ? steps[0]
        : steps[(4 * reviews / most).ceil().clamp(1, 4)];

    // The first day of each month in the grid, as its week and its day of the week. A month that
    // starts on the first square has no line before it.
    final starts = <_MonthStart>[
      for (var day = start + 1; day <= today; day++)
        if (_date(day).day == 1)
          _MonthStart(
            week: (day - start) ~/ 7,
            weekday: (day - start) % 7,
            name: DateFormat.MMM(context.l10n.localeName).format(_date(day)),
          ),
    ];
    final labelStyle = theme.textTheme.labelSmall!.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
    );
    final scaler = MediaQuery.textScalerOf(context);
    final labels = [
      for (final month in starts)
        TextPainter(
          text: TextSpan(text: month.name, style: labelStyle),
          textDirection: TextDirection.ltr,
          textScaler: scaler,
        )..layout(),
    ];
    // The height above the squares that the tilted lines and their names take.
    var header = 0.0;
    for (final label in labels) {
      final along = label.width + _MonthLines.before + _MonthLines.after;
      header = math.max(
        header,
        along * math.cos(_MonthLines.tilt) +
            (label.height + _MonthLines.lift) * math.sin(_MonthLines.tilt),
      );
    }

    final columns = <Widget>[];
    for (var week = 0; week < heatmapWeeks; week++) {
      final sunday = start + week * 7;
      columns.add(
        SizedBox(
          width: week == heatmapWeeks - 1 ? cell : cell + gap,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (var i = 0; i < 7; i++)
                Padding(
                  padding: EdgeInsets.only(bottom: gap),
                  child: sunday + i > today
                      ? SizedBox(width: cell, height: cell)
                      : _Day(
                          date: _date(sunday + i),
                          reviews: count(sunday + i),
                          color: shade(count(sunday + i)),
                          size: cell,
                        ),
                ),
            ],
          ),
        ),
      );
    }
    return CustomPaint(
      foregroundPainter: _MonthLines(
        starts: starts,
        labels: labels,
        cell: cell,
        gap: gap,
        top: header.ceilToDouble(),
        // The colour of a day with no review, so the lines are no darker than the squares.
        color: steps[0],
      ),
      child: Padding(
        padding: EdgeInsets.only(top: header.ceilToDouble()),
        child: Row(mainAxisSize: MainAxisSize.min, children: columns),
      ),
    );
  }
}

/// The first day of a month in the grid.
class _MonthStart {
  const _MonthStart({
    required this.week,
    required this.weekday,
    required this.name,
  });

  /// The column of the day, from 0.
  final int week;

  /// The row of the day, from 0 for Sunday.
  final int weekday;
  final String name;
}

/// The lines between the months, and the names of the months on them.
class _MonthLines extends CustomPainter {
  _MonthLines({
    required this.starts,
    required this.labels,
    required this.cell,
    required this.gap,
    required this.top,
    required this.color,
  });

  /// The angle of the line above the squares off the vertical.
  static const double tilt = 30 * math.pi / 180;

  /// The length of the tilted line before the name, and after it.
  static const double before = 3;
  static const double after = 2;

  /// The space between the line and the bottom of the name.
  static const double lift = 1;

  final List<_MonthStart> starts;
  final List<TextPainter> labels;
  final double cell;
  final double gap;

  /// The y of the top of the squares.
  final double top;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..strokeWidth = 1
      ..style = PaintingStyle.stroke;
    final week = cell + gap;
    // The middle of the gap before the column `column`, and above the row `row`.
    double x(int column) => column * week - gap / 2;
    double y(int row) => top + row * week - gap / 2;
    final bottom = top + 6 * week + cell;
    for (final (index, month) in starts.indexed) {
      // The month starts in the column `week`. On a Sunday, the line is the gap before the
      // column. Else it goes up the gap before the column to the row of the 1st, across the column
      // above that row, and up the gap after the column.
      final Path path;
      final double xTop;
      if (month.weekday == 0) {
        xTop = x(month.week);
        path = Path()
          ..moveTo(xTop, bottom)
          ..lineTo(xTop, top);
      } else {
        xTop = x(month.week + 1);
        path = Path()
          ..moveTo(x(month.week), bottom)
          ..lineTo(x(month.week), y(month.weekday))
          ..lineTo(xTop, y(month.weekday))
          ..lineTo(xTop, top);
      }
      canvas.drawPath(path, paint);

      // Above the squares, the line leans right, and the name stands on it.
      final label = labels[index];
      final length = before + label.width + after;
      canvas.save();
      canvas.translate(xTop, top);
      canvas.rotate(tilt - math.pi / 2);
      canvas.drawLine(Offset.zero, Offset(length, 0), paint);
      label.paint(canvas, Offset(before, -label.height - lift));
      canvas.restore();
    }
  }

  @override
  bool shouldRepaint(_MonthLines old) =>
      old.starts != starts ||
      old.cell != cell ||
      old.gap != gap ||
      old.top != top ||
      old.color != color;
}

class _Day extends StatelessWidget {
  const _Day({
    required this.date,
    required this.reviews,
    required this.color,
    required this.size,
  });

  final DateTime date;
  final int reviews;
  final Color color;
  final double size;

  @override
  Widget build(BuildContext context) {
    final when = shortDate(context.l10n, date);
    final what = context.l10n.reviewCount(reviews);
    return Tooltip(
      message: '$what · $when',
      waitDuration: const Duration(milliseconds: 200),
      child: SizedBox(
        width: size,
        height: size,
        child: ColoredBox(color: color),
      ),
    );
  }
}
