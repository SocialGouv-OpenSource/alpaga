// Branche jetable (#1489) : fabrique des photos (12 Mpx et aperçu de 720 px) et des avatars, sans personne dessus.
// Usage : images <dossier>
import AppKit
func image(_ l: Int, _ h: Int, _ graine: Int, _ grains: Int) -> CGImage {
  let c = CGContext(data: nil, width: l, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
  var x = UInt64(graine &* 7919 &+ 1)
  func hasard() -> CGFloat { x = x &* 6364136223846793005 &+ 1442695040888963407; return CGFloat(x >> 40) / CGFloat(1 << 24) }
  for _ in 0..<grains {
    c.setFillColor(CGColor(red: hasard(), green: hasard(), blue: hasard(), alpha: 0.6))
    let t = CGFloat(l) * (0.02 + 0.2 * hasard())
    c.fillEllipse(in: CGRect(x: hasard() * CGFloat(l), y: hasard() * CGFloat(h), width: t, height: t))
  }
  return c.makeImage()!
}
func ecrire(_ i: CGImage, _ nom: String, _ type: NSBitmapImageRep.FileType) {
  try! NSBitmapImageRep(cgImage: i).representation(using: type, properties: [.compressionFactor: 0.85])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1] + "/" + nom))
}
for i in 0..<20 {
  ecrire(image(4032, 3024, i + 1, 900), "\(i)-entiere.jpg", .jpeg)
  ecrire(image(640, 480, i + 1, 900), "\(i)-apercu.jpg", .jpeg)
  ecrire(image(2880, 1800, i + 1, 900), "\(i)-capture.jpg", .jpeg)
}
for i in 0..<60 { ecrire(image(96, 96, i + 100, 12), "a-\(i).png", .png) }
