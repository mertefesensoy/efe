<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/efe-logo-dark.svg">
    <img src="assets/logo/efe-logo.svg" alt="Efe" width="260">
  </picture>
</p>

<p align="center">
  Efe, yapay zekâ modelleri geliştirmek için bir programlama dilidir. Tensör boyutlarını, programınız çalışmadan önce denetler.
</p>

<p align="center">
  <a href="README.md">English</a> | <b>Türkçe</b> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a>
</p>

> Bu çeviri, İngilizce README'nin 26 Aralık 2026 tarihli sürümünü ([73e7db2](https://github.com/mertefesensoy/efe/blob/73e7db2/README.md)) izler.
> İkisi arasında fark varsa İngilizcesi geçerlidir. Düzeltme önerilerinizi bekleriz.

<p align="center">
  <a href="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml"><img src="https://github.com/mertefesensoy/efe/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0-0a43f5" alt="Lisans: Apache 2.0"></a>
  <img src="https://img.shields.io/badge/status-preview-0a43f5" alt="Durum: ön sürüm">
</p>

<p align="center">
  <img src="assets/efe-demo.gif" width="760" alt="Üstte bir editörün, altta bir terminalin göründüğü bir kayıt. learn.efe programı self.W @ x çarpımını yapıyor. efe check komutu bunu kabul etmiyor ve uymayan boyutları gösteriyor: [4, 1] @ [N, 4], 1 ≠ N. Satır x @ self.W olarak düzeltiliyor ve denetim ok diyor. Ardından efe run modeli eğitiyor: loss 16.8'den 0.0000028'e düşüyor, öğrenilen sayılar da 2, -1, 0.5 ve 3'e çok yaklaşıyor.">
</p>

## Efe neler yapabilir?

- **Boyut hatalarını erken bulur.** Bir tensörün boyutları, türünün bir parçasıdır ve `N` gibi adlar alabilir. İki boyut
  birbirine uymuyorsa `efe check`, daha hiçbir şey çalışmadan hem hatanın yerini hem de iki boyutu gösterir. Yalnızca
  program çalışırken belli olan boyutlar da o sırada denetlenir.
- **Gradyan hesaplar.** `grad(loss, wrt: model)`, modelin her parametresinin gradyanını verir.
  `model - 0.2 * grad(loss, wrt: model)` ise eğitimin tam bir adımıdır.
- **Modelleri katmanlarla tanımlar.** Sayı türleri `f64`'ten `f16`, `bf16` ve `i4`'e kadar uzanır.
- **Modelin çevresindeki işleri de yapar:** metin, liste, map, enum, `match`, dosya ve modüllerle çalışır.
- **Hatalarda yardımcı olur.** Her hata mesajı hatanın yerini gösterir, birçoğu nasıl düzelteceğinizi de söyler.
- **Kendi ayakları üzerinde durur.** Efe ne dışarıdan bir paket kullanır ne de LLVM. Assembler'ı ve `.exe` dosyalarını yazan
  bölümü Efe ile yazılmıştır. CI, assembler'ın ürettiği baytları LLVM'inkilerle karşılaştırır.

## Başlangıç

Efe henüz bir ön sürüm. 0.1.0 sürümü Windows, macOS ve Linux'ta çalışır.

**1. Sisteminize uygun zip dosyasını indirip açın.** Bütün dosyalar [0.1.0 sürümünün sayfasında](https://github.com/mertefesensoy/efe/releases/tag/v0.1.0).

- **Windows,** x86-64: [efe-0.1.0-windows-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-windows-x86_64.zip)
- **macOS,** Apple çipli Mac: [efe-0.1.0-macos-apple.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-apple.zip)
- **macOS,** Intel çipli Mac: [efe-0.1.0-macos-intel.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-macos-intel.zip)
- **Linux,** x86-64, glibc 2.31 veya daha yenisi: [efe-0.1.0-linux-x86_64.zip](https://github.com/mertefesensoy/efe/releases/download/v0.1.0/efe-0.1.0-linux-x86_64.zip)

Dosyalar imzalı değil. Bu yüzden Windows veya macOS sizi uyarabilir ya da `efe`'yi engelleyebilir. O durumda ne yapacağınızı ve
indirdiğiniz dosyayı nasıl kontrol edeceğinizi zip içindeki `START.txt` (İngilizce) anlatır. Başka bir sistem kullanıyorsanız
[Efe'yi kaynak kodundan derleyin](#efeyi-kaynak-kodundan-derleme).

**2. `efe-0.1.0` klasöründe bir terminal açın** ve ilk örneği çalıştırın. Windows'ta:

```powershell
.\efe.exe run examples\hello.efe
```

macOS ve Linux'ta:

```sh
./efe run examples/hello.efe
```

```text
y [[1.25, 0.5], [0.0, 1.5]]
sum 3.25 mean: 0.8125 positive: 3
```

Bu sayfanın devamında ve rehberde yalnızca `efe` yazar. Zip dosyasını kullanıyorsanız onun yerine Windows'ta `.\efe.exe`, macOS ve
Linux'ta `./efe` yazın ve bu klasörde kalın.

**3. Şu programı aynı klasöre `first.efe` adıyla kaydedin:**

```efe
fn main() {
    print("Hello from Efe!");

    let x: tensor[f32; 2, 3] = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
    print(x @ x.T);
}
```

**4. Çalıştırın:**

```sh
efe run first.efe
```

```text
Hello from Efe!
[[14.0, 32.0], [32.0, 77.0]]
```

Şimdi `x @ x.T` yerine `x @ x` yazıp programı yeniden çalıştırın: ilk boyut hatanızı göreceksiniz. Efe'yi kaldırmak
isterseniz klasörü silmeniz yeterlidir.

### Efe'yi kaynak kodundan derleme

Komutlar Windows, Linux ve macOS'ta aynıdır. Böylece Efe'nin en yeni hâlini alırsınız. Bu, 0.1.0 sürümünden daha yeni olabilir.

**1. [Git](https://git-scm.com/downloads) ve [Rust](https://rustup.rs) kurun.** Rust'ın 1.85 veya daha yeni bir sürümü gerekir.
Rust ayrıca bir linker kullanır. Linker şunlarla birlikte gelir:

- **Windows:** Visual Studio'nun C++ derleme araçları
- **Linux:** `gcc` gibi bir C derleyicisi
- **macOS:** Apple'ın komut satırı araçları

**2. Efe'yi kurun.** Bunun için yeni bir terminal açın. Kurulum bir veya birkaç dakika sürer:

```sh
git clone https://github.com/mertefesensoy/efe.git
cd efe
cargo install --locked --path crates/efe_cli
```

Artık `efe` her klasörde çalışır. `efe run examples/hello.efe` ilk örneği çalıştırır. Efe'yi kaldırmak isterseniz
`cargo uninstall efe_cli` yeterlidir.

## Örnekler

Örnekleri, içinde `examples` bulunan klasörden çalıştırın, örneğin `efe run examples/learn.efe`.

| Örnek | Ne gösterir? | Süre | Veri |
|---|---|---|---|
| [`learn.efe`](examples/learn.efe) | Yukarıdaki demo: dört sayıyı öğrenen bir model | Bir saniyeden kısa | Gerekmez |
| [`hello.efe`](examples/hello.efe) | İlk katman, bir döngü ve `print` | Bir saniyeden kısa | Gerekmez |
| [`strings.efe`](examples/strings.efe) | Kelime sayma ve bitleri paketleme | Bir saniyeden kısa | Gerekmez |
| [`enums.efe`](examples/enums.efe) | Metin olarak yazılmış formüller için küçük bir hesap makinesi, enum ve `match` ile | Bir saniyeden kısa | Gerekmez |
| [`primes.efe`](examples/primes.efe) | İç içe iki döngüyle asal sayılar. `efe build` ondan bir Windows programı üretebilir | Bir saniyeden kısa | Gerekmez |
| [`mnist_mlp.efe`](examples/mnist_mlp.efe) | El yazısı rakamları okuyan bir ağ, %95'ini doğru okur | Yaklaşık 12 saniye | [MNIST](docs/reference.md#training-on-mnist) |
| [`tiny_transformer.efe`](examples/tiny_transformer.efe) | Harf harf, Shakespeare tarzında metin yazmayı öğrenen küçük bir transformer; yazdıklarında hâlâ çok sayıda uydurma kelime var | Yaklaşık 7 dakika | [Tiny Shakespeare](docs/reference.md#training-on-tiny-shakespeare) |

Süreler, Intel Core i7-13650HX işlemcili bir dizüstü bilgisayarda, başka hiçbir şey çalışmazken ölçüldü. "Veri" sütunundaki
bağlantılar verinin nasıl indirileceğini gösterir. [Örnekler sayfası](docs/examples.md) (İngilizce) her biri hakkında daha fazla
bilgi verir ve ne yazdırdığını gösterir.

## Native programlar

`efe build`, bir programdan x86-64 Windows için `.exe` dosyası üretir. Komut Windows, Linux ve macOS'te çalışır. Dosya ise yalnızca
Windows'ta çalışır ve bunun için Efe'nin kurulu olması gerekmez.

```sh
efe build examples/primes.efe
```

Bu komut, bulunduğunuz klasöre `primes.exe` dosyasını yazar. Windows'ta onu `.\primes.exe` ile çalıştırabilirsiniz. Çıktısı
`efe run examples/primes.efe` ile aynıdır.

Bu kısım deneyseldir. Derleyicisi Efe'nin kendisiyle yazılıyor ve şimdilik dilin küçük bir bölümünü destekliyor. 0.1.0 sürümü,
bu README'de, rehberde ve örneklerde bulunan 37 programdan 3 tanesini derleyebiliyor. `main` dalındaki sürüm ise 11 tanesini
derleyebiliyor. `efe check`'in reddettiği, bilerek hatalı yazılmış programlar bu sayılara dahil değildir. Diğer programlarda
`efe build`, henüz derleyemediği ilk yeri gösterir.

## Henüz olmayanlar

- **Native programların çoğu.** `efe build` şimdilik dilin küçük bir bölümünü destekler ve yalnızca Windows için program üretir.
  `efe run`, programınızı derlemeden, tek bir işlemci çekirdeğinde yorumlar. GPU desteği yoktur.
- **Dilin bazı parçaları.** Tuple, closure, `break`, `continue` ve `+=` yoktur. Yalnızca `layer` kendi fonksiyonlarına sahip
  olabilir, `struct` olamaz.
- **Dilin çevresindeki araçlar.** Paket yöneticisi ve editör desteği yoktur.
- **Kararlılık.** Dil, bir sürümden diğerine hâlâ değişebilir.

## Devamı

- **[Rehber](docs/guide/)** (İngilizce) sıfırdan başlar ve kısa sayfalardan oluşur.
- **[Referans](docs/reference.md)** (İngilizce) dilin bütün kurallarını, araçların nasıl derlendiğini ve test edildiğini
  anlatır.
- **[Derleyici planı](docs/self-hosting/compiler.md)** (İngilizce) Efe'nin kendi kendini derlemeyi nasıl öğrendiğini gösterir.

## Efe nasıl geliştiriliyor?

Efe'yi ben tasarlıyorum, kararlarını da ben veriyorum. Kod, yapay zekâ kodlama ajanlarıyla yazılıyor ve Windows, macOS ve
Linux'ta test ediliyor.

## Katkıda bulunma

Hata bildirimleri, fikirler ve pull request'ler memnuniyetle karşılanır: [CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce).
Güvenlik sorunlarını lütfen [gizli olarak](SECURITY.md) bildirin.

## Lisans

Copyright 2026 Mert Efe Şensoy. Efe, [Apache License 2.0](LICENSE) ile lisanslanmıştır.
