import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'l10n.dart';
import 'rust/api.dart' show Stroke;

/// The side of the box of KanjiVG, in which the strokes lie.
const _box = 109.0;

/// The side of the cell of 1 stroke, and the smallest side that a narrow page gives it.
const _cell = 56.0;
const _smallestCell = 40.0;

/// The most columns of stroke cells: in a window narrower than [_compactWidth], such as that of a
/// phone, and in a wider one, such as that of a desktop.
const _compactColumns = 6;
const _wideColumns = 10;

/// The width of a compact window, below which a row of cells is shorter: the compact window class
/// of Material.
const _compactWidth = 600.0;

/// The width of a stroke in the box of KanjiVG, as KanjiVG draws it, and the narrowest that a
/// stroke is drawn on the screen.
const _strokeWidth = 3.0;
const _thinnestStroke = 1.5;

/// The dots of the grid: a dot, then a gap. The side of a cell is a whole number of them, so that
/// the lines of 2 cells side by side put their dots in the same places.
const _dot = 1.5;
const _dotGap = 2.5;
const _dotPeriod = _dot + _dotGap;

/// The stroke order of a kanji: a cell for each stroke, in 1 grid of dotted lines, each cell with a
/// dotted cross at its centre. The cell of a stroke shows the strokes before it, the stroke in
/// vermilion with a dot at its start, and the strokes after it faintly. The cells fill rows of
/// [_compactColumns] in a compact window and [_wideColumns] in a wider one, so a kanji of more
/// strokes takes more rows. If the page has no room for a row, the cells shrink so that it keeps
/// its columns, down to [_smallestCell]; past that, a row takes as many columns as fit.
class StrokeChart extends StatefulWidget {
  const StrokeChart({super.key, required this.strokes});

  /// The strokes in the order of writing. There is 1 at least.
  final List<Stroke> strokes;

  @override
  State<StrokeChart> createState() => _StrokeChartState();
}

class _StrokeChartState extends State<StrokeChart> {
  late List<Path> _paths = _pathsOf(widget.strokes);

  @override
  void didUpdateWidget(StrokeChart old) {
    super.didUpdateWidget(old);
    if (old.strokes != widget.strokes) _paths = _pathsOf(widget.strokes);
  }

  static List<Path> _pathsOf(List<Stroke> strokes) => [
    for (final stroke in strokes) _pathOf(stroke),
  ];

  /// The path of a stroke: the start point, then 6 numbers for each curve.
  static Path _pathOf(Stroke stroke) {
    final p = stroke.path;
    final path = Path()..moveTo(p[0], p[1]);
    for (var i = 2; i + 5 < p.length; i += 6) {
      path.cubicTo(p[i], p[i + 1], p[i + 2], p[i + 3], p[i + 4], p[i + 5]);
    }
    return path;
  }

  @override
  Widget build(BuildContext context) {
    final count = widget.strokes.length;
    return LayoutBuilder(
      builder: (context, constraints) {
        // The columns: 6 or 10, by the width of the window, or fewer for fewer strokes, with
        // smaller cells if they must be, or as many as fit.
        final compact = MediaQuery.sizeOf(context).width < _compactWidth;
        final most = compact ? _compactColumns : _wideColumns;
        final width = constraints.maxWidth - 1;
        final wanted = math.min(most, count);
        final fitting = width / wanted ~/ _dotPeriod * _dotPeriod;
        final cell = fitting.clamp(_smallestCell, _cell).toDouble();
        final fit = (width / cell).floor();
        final columns = math.max(1, math.min(fit, wanted));
        final rows = (count + columns - 1) ~/ columns;
        final grid = _Grid(columns: columns, side: cell);
        final colors = Theme.of(context).colorScheme;
        return Semantics(
          label: context.l10n.strokeOrder(count),
          child: SizedBox(
            width: columns * cell + 1,
            height: rows * cell + 1,
            child: CustomPaint(
              painter: _StrokeChartPainter(
                strokes: widget.strokes,
                paths: _paths,
                grid: grid,
                colors: colors,
              ),
            ),
          ),
        );
      },
    );
  }
}

/// The places of the cells of the chart.
class _Grid {
  const _Grid({required this.columns, required this.side});

  /// The columns of the stroke cells.
  final int columns;

  /// The side of a cell.
  final double side;

  /// The cell of the stroke with the index `i`: the cells fill their columns row by row.
  Rect cell(int i) =>
      Rect.fromLTWH((i % columns) * side, (i ~/ columns) * side, side, side);
}

class _StrokeChartPainter extends CustomPainter {
  _StrokeChartPainter({
    required this.strokes,
    required this.paths,
    required this.grid,
    required this.colors,
  });

  final List<Stroke> strokes;
  final List<Path> paths;
  final _Grid grid;
  final ColorScheme colors;

  @override
  void paint(Canvas canvas, Size size) {
    final line = Paint()
      ..color = colors.outlineVariant
      ..strokeWidth = 1;
    final cross = Paint()
      ..color = colors.outlineVariant.withValues(alpha: 0.5)
      ..strokeWidth = 1;
    for (var i = 0; i < strokes.length; i++) {
      _drawFrame(canvas, grid.cell(i), line, cross);
    }

    // The cell of each stroke: the strokes before it, then it, then the strokes after it faintly.
    final ink = colors.onSurface;
    final vermilion = colors.primary;
    final faint = colors.onSurface.withValues(alpha: 0.12);
    for (var i = 0; i < strokes.length; i++) {
      _drawStrokes(canvas, grid.cell(i), i, (j) {
        if (j < i) return ink;
        if (j == i) return vermilion;
        return faint;
      });
    }
  }

  /// Draws the dotted border of a cell, and the dotted cross at its centre.
  void _drawFrame(Canvas canvas, Rect rect, Paint line, Paint cross) {
    // Half a pixel in, so that a line of 1 pixel is sharp.
    final r = rect.translate(0.5, 0.5);
    _dotted(canvas, r.topLeft, r.topRight, line);
    _dotted(canvas, r.bottomLeft, r.bottomRight, line);
    _dotted(canvas, r.topLeft, r.bottomLeft, line);
    _dotted(canvas, r.topRight, r.bottomRight, line);
    _dotted(canvas, r.centerLeft, r.centerRight, cross);
    _dotted(canvas, r.topCenter, r.bottomCenter, cross);
  }

  void _dotted(Canvas canvas, Offset from, Offset to, Paint paint) {
    final length = (to - from).distance;
    final direction = (to - from) / length;
    for (var t = 0.0; t < length; t += _dotPeriod) {
      canvas.drawLine(
        from + direction * t,
        from + direction * math.min(t + _dot, length),
        paint,
      );
    }
  }

  /// Draws the strokes in `rect`, each in the colour that `color` gives for its index, and a dot
  /// at the start of the stroke `current`.
  void _drawStrokes(
    Canvas canvas,
    Rect rect,
    int current,
    Color Function(int) color,
  ) {
    final scale = rect.width / _box;
    final width = math.max(_strokeWidth * scale, _thinnestStroke) / scale;
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = width
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.save();
    canvas.translate(rect.left, rect.top);
    canvas.scale(scale);
    // The later strokes first, as they are faint, so that the others cross over them, and the
    // stroke `current` last, over all.
    for (var i = paths.length - 1; i >= 0; i--) {
      if (i != current) canvas.drawPath(paths[i], paint..color = color(i));
    }
    canvas.drawPath(paths[current], paint..color = color(current));
    final p = strokes[current].path;
    canvas.drawCircle(
      Offset(p[0], p[1]),
      width * 1.1,
      Paint()..color = color(current),
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_StrokeChartPainter old) =>
      old.paths != paths ||
      old.grid.columns != grid.columns ||
      old.grid.side != grid.side ||
      old.colors != colors;
}
