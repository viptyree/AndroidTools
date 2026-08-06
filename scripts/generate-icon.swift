#!/usr/bin/env swift

import AppKit
import CoreGraphics
import Foundation

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let support = root.appendingPathComponent("Support", isDirectory: true)
let iconset = support.appendingPathComponent("AppIcon.iconset", isDirectory: true)
try FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)

func scaled(_ value: CGFloat, for size: CGFloat) -> CGFloat {
    value * size / 1024
}

func roundedPath(_ rect: CGRect, radius: CGFloat) -> CGPath {
    CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

func drawArrow(
    context: CGContext,
    from start: CGPoint,
    to end: CGPoint,
    lineWidth: CGFloat,
    headSize: CGFloat,
    color: CGColor
) {
    context.saveGState()
    context.setStrokeColor(color)
    context.setFillColor(color)
    context.setLineWidth(lineWidth)
    context.setLineCap(.round)
    context.setLineJoin(.round)
    context.move(to: start)
    context.addLine(to: end)
    context.strokePath()

    let angle = atan2(end.y - start.y, end.x - start.x)
    let left = CGPoint(
        x: end.x - headSize * cos(angle - .pi / 6),
        y: end.y - headSize * sin(angle - .pi / 6)
    )
    let right = CGPoint(
        x: end.x - headSize * cos(angle + .pi / 6),
        y: end.y - headSize * sin(angle + .pi / 6)
    )
    context.move(to: end)
    context.addLine(to: left)
    context.addLine(to: right)
    context.closePath()
    context.fillPath()
    context.restoreGState()
}

func renderIcon(size pixels: Int) throws -> Data {
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: pixels,
        pixelsHigh: pixels,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    ), let graphics = NSGraphicsContext(bitmapImageRep: bitmap) else {
        throw NSError(domain: "AndroidTools.Icon", code: 1)
    }

    let size = CGFloat(pixels)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = graphics
    let context = graphics.cgContext
    context.setAllowsAntialiasing(true)
    context.setShouldAntialias(true)
    context.clear(CGRect(x: 0, y: 0, width: size, height: size))

    let outer = CGRect(
        x: scaled(54, for: size),
        y: scaled(54, for: size),
        width: scaled(916, for: size),
        height: scaled(916, for: size)
    )
    let outerPath = roundedPath(outer, radius: scaled(220, for: size))
    context.addPath(outerPath)
    context.clip()

    let gradient = CGGradient(
        colorsSpace: CGColorSpaceCreateDeviceRGB(),
        colors: [
            CGColor(red: 0.035, green: 0.075, blue: 0.19, alpha: 1),
            CGColor(red: 0.055, green: 0.30, blue: 0.62, alpha: 1),
            CGColor(red: 0.02, green: 0.62, blue: 0.68, alpha: 1)
        ] as CFArray,
        locations: [0, 0.58, 1]
    )!
    context.drawLinearGradient(
        gradient,
        start: CGPoint(x: outer.minX, y: outer.maxY),
        end: CGPoint(x: outer.maxX, y: outer.minY),
        options: []
    )

    context.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 0.08))
    context.fillEllipse(in: CGRect(
        x: scaled(520, for: size),
        y: scaled(530, for: size),
        width: scaled(560, for: size),
        height: scaled(560, for: size)
    ))
    context.setFillColor(CGColor(red: 0.02, green: 0.08, blue: 0.18, alpha: 0.12))
    context.fillEllipse(in: CGRect(
        x: scaled(-120, for: size),
        y: scaled(-160, for: size),
        width: scaled(620, for: size),
        height: scaled(620, for: size)
    ))

    context.resetClip()

    let phone = CGRect(
        x: scaled(352, for: size),
        y: scaled(208, for: size),
        width: scaled(320, for: size),
        height: scaled(608, for: size)
    )
    context.setShadow(
        offset: CGSize(width: 0, height: scaled(-18, for: size)),
        blur: scaled(34, for: size),
        color: CGColor(gray: 0, alpha: 0.28)
    )
    context.setFillColor(CGColor(red: 0.96, green: 0.98, blue: 1, alpha: 1))
    context.addPath(roundedPath(phone, radius: scaled(58, for: size)))
    context.fillPath()
    context.setShadow(offset: .zero, blur: 0, color: nil)

    let screen = phone.insetBy(dx: scaled(28, for: size), dy: scaled(58, for: size))
    context.setFillColor(CGColor(red: 0.035, green: 0.075, blue: 0.15, alpha: 1))
    context.addPath(roundedPath(screen, radius: scaled(34, for: size)))
    context.fillPath()

    context.setFillColor(CGColor(red: 0.26, green: 0.86, blue: 0.58, alpha: 1))
    context.fillEllipse(in: CGRect(
        x: scaled(492, for: size),
        y: scaled(246, for: size),
        width: scaled(40, for: size),
        height: scaled(40, for: size)
    ))
    context.setFillColor(CGColor(red: 0.64, green: 0.72, blue: 0.82, alpha: 1))
    context.addPath(roundedPath(CGRect(
        x: scaled(455, for: size),
        y: scaled(762, for: size),
        width: scaled(114, for: size),
        height: scaled(12, for: size)
    ), radius: scaled(6, for: size)))
    context.fillPath()

    let cyan = CGColor(red: 0.20, green: 0.90, blue: 0.96, alpha: 1)
    let amber = CGColor(red: 1.00, green: 0.68, blue: 0.22, alpha: 1)
    drawArrow(
        context: context,
        from: CGPoint(x: scaled(222, for: size), y: scaled(590, for: size)),
        to: CGPoint(x: scaled(470, for: size), y: scaled(590, for: size)),
        lineWidth: scaled(58, for: size),
        headSize: scaled(112, for: size),
        color: cyan
    )
    drawArrow(
        context: context,
        from: CGPoint(x: scaled(802, for: size), y: scaled(430, for: size)),
        to: CGPoint(x: scaled(554, for: size), y: scaled(430, for: size)),
        lineWidth: scaled(58, for: size),
        headSize: scaled(112, for: size),
        color: amber
    )

    NSGraphicsContext.restoreGraphicsState()
    guard let data = bitmap.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "AndroidTools.Icon", code: 2)
    }
    return data
}

let variants: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024)
]

for (name, size) in variants {
    try renderIcon(size: size).write(to: iconset.appendingPathComponent(name), options: .atomic)
}
try renderIcon(size: 1024).write(to: support.appendingPathComponent("AppIcon-1024.png"), options: .atomic)
print("Generated icon PNGs in \(iconset.path)")
