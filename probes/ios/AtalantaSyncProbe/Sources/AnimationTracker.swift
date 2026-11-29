// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import QuartzCore
import UIKit

/// Tracks active CALayer animations to detect when the UI is animating.
///
/// **Carousel tolerance**: Repeating animations (e.g., auto-scrolling carousels,
/// looping progress indicators) are excluded from the idle count after a grace
/// period. Only finite, transient animations block idle detection.
final class AnimationTracker {
    static var shared: AnimationTracker?

    private let stateTracker: AppStateTracker
    private var displayLink: CADisplayLink?
    private var trackedLayers: NSHashTable<CALayer> = .weakObjects()
    private var lastAnimationCount: Int = 0

    /// Layers whose animations have been continuously active for longer than
    /// `continuousAnimationGracePeriod` are considered "ambient" and excluded
    /// from idle blocking.
    private var layerFirstSeen: [ObjectIdentifier: CFTimeInterval] = [:]

    /// How long an animation must run continuously before it's classified as
    /// ambient/repeating and excluded from the idle count (default: 2 seconds).
    var continuousAnimationGracePeriod: CFTimeInterval = 2.0

    init(stateTracker: AppStateTracker) {
        self.stateTracker = stateTracker
    }

    func install() {
        AnimationTracker.shared = self

        // Swizzle CALayer animation methods
        Self.swizzle(
            cls: CALayer.self,
            original: #selector(CALayer.add(_:forKey:)),
            replacement: #selector(CALayer.atalanta_addAnimation(_:forKey:))
        )
        Self.swizzle(
            cls: CALayer.self,
            original: #selector(CALayer.removeAllAnimations),
            replacement: #selector(CALayer.atalanta_removeAllAnimations)
        )

        // Display link for periodic reconciliation
        displayLink = CADisplayLink(target: self, selector: #selector(tick))
        displayLink?.add(to: .main, forMode: .common)
    }

    @objc private func tick() {
        let now = CACurrentMediaTime()
        var activeCount = 0
        var currentLayerIds = Set<ObjectIdentifier>()

        for layer in trackedLayers.allObjects {
            guard let keys = layer.animationKeys(), !keys.isEmpty else { continue }

            let layerId = ObjectIdentifier(layer)
            currentLayerIds.insert(layerId)

            // Track when we first saw this layer animating
            if layerFirstSeen[layerId] == nil {
                layerFirstSeen[layerId] = now
            }

            let firstSeen = layerFirstSeen[layerId] ?? now
            let duration = now - firstSeen

            // An animation kept after it ended (isRemovedOnCompletion false,
            // as UIKit's iOS 26 navigation transitions leave them) is still
            // listed but moves nothing: it held every step at the settle cap.
            let layerNow = layer.convertTime(now, from: nil)
            let live = keys.compactMap { layer.animation(forKey: $0) }.filter { anim in
                Self.stillRunning(anim, at: layerNow)
            }
            if live.isEmpty { continue }

            // Check if ALL animations on this layer are repeating/infinite
            let allRepeating = live.allSatisfy { anim in
                return anim.repeatCount == .infinity
                    || anim.repeatCount > 100
                    || (anim.repeatCount > 0 && anim.repeatDuration > self.continuousAnimationGracePeriod)
            }

            // Exclude layer if it's been continuously animating past the grace period
            // AND all its animations are repeating (carousel, spinner, etc.)
            if allRepeating && duration > continuousAnimationGracePeriod {
                continue // ambient animation — don't count toward idle blocking
            }

            activeCount += 1
        }

        // Clean up tracking for layers that stopped animating
        layerFirstSeen = layerFirstSeen.filter { currentLayerIds.contains($0.key) }

        let delta = activeCount - lastAnimationCount
        if delta > 0 {
            for _ in 0..<delta { stateTracker.incrementAnimation() }
        } else if delta < 0 {
            for _ in 0..<(-delta) { stateTracker.decrementAnimation() }
        }
        lastAnimationCount = activeCount
    }

    static func stillRunning(_ anim: CAAnimation, at layerTime: CFTimeInterval) -> Bool {
        // A duration that never ends can't be waited out: iOS 26's glass
        // controls keep CAMatchMove/CAMatchPropertyAnimation (duration inf,
        // no repeat) on their CASDFElementLayer for as long as they show,
        // and every step after a navigation push waited out the settle cap.
        if !anim.duration.isFinite {
            return false
        }
        if anim.isRemovedOnCompletion || anim.beginTime == 0 || anim.duration <= 0 {
            return true
        }
        var total = anim.repeatDuration > 0
            ? anim.repeatDuration
            : anim.duration * Double(max(anim.repeatCount, 1))
        if anim.autoreverses {
            total *= 2
        }
        if anim.speed == 0 {
            return true
        }
        return !total.isFinite || layerTime < anim.beginTime + (total - anim.timeOffset) / Double(abs(anim.speed))
    }

    func trackLayer(_ layer: CALayer) {
        trackedLayers.add(layer)
    }

    func untrackLayer(_ layer: CALayer) {
        let layerId = ObjectIdentifier(layer)
        layerFirstSeen.removeValue(forKey: layerId)
        trackedLayers.remove(layer)
    }

    private static func swizzle(cls: AnyClass, original: Selector, replacement: Selector) {
        guard let originalMethod = class_getInstanceMethod(cls, original),
              let replacementMethod = class_getInstanceMethod(cls, replacement)
        else { return }
        method_exchangeImplementations(originalMethod, replacementMethod)
    }
}

extension CALayer {
    @objc func atalanta_addAnimation(_ animation: CAAnimation, forKey key: String?) {
        AnimationTracker.shared?.trackLayer(self)
        atalanta_addAnimation(animation, forKey: key) // calls original (swizzled)
    }

    @objc func atalanta_removeAllAnimations() {
        atalanta_removeAllAnimations() // calls original
        AnimationTracker.shared?.untrackLayer(self)
    }
}
