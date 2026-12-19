# Soundify yenilikleri. Her sürüm "## sürüm" ile başlar; maddeler "- [simge] Başlık: açıklama".
# Simgeler: istatistik, soz, ses, telefon, kilit, hiz, sihir, guvenlik, duzelt, guncelle.
# Aynı metin GitHub sürüm notlarına da gider (scripts/release.sh).

## 0.5.14
- [duzelt] Karıştır bütün şarkıları çalıyor: Spotify Connect ile çalarken uygulama sıradaki şarkının yalnız Connect'e verilen listede olup olmadığına bakıyordu, Connect'in çalacağı şarkı olup olmadığına değil. Sıra değişince (şarkı çalarken karıştırmayı açıp kapatınca, listede arayıp karıştırınca) Connect eski sırayla sürüyor, aradaki şarkılar atlanıyordu. Başka cihaza aktarırken zaten karışık olan sıra bir daha karıştırılmıyor.

## 0.5.13
- [duzelt] Bütün beğeniler gerçekten görünüyor: Büyük kütüphanede beğenilerin çoğu hiç yüklenmiyordu. Parça bilgileri tek tek isteniyor, Spotify birkaç yüz istekten sonra cevap vermeyi kesiyordu; 6.000'den fazla beğenide yalnız ~300'ünün adı geliyor, gerisi aramada hiç çıkmıyordu (bir sanatçının şarkılarının yalnız bir kısmı görünüyordu). Artık bilgiler 200'lük topluca isteniyor, bütün beğeniler yükleniyor.
- [sayfa] Sanatçı sayfasında diskografi kaybolmuyor: Windows'ta bellek tasarrufu birkaç saniyede bir baktığın sayfayı siliyor ve bir daha istemiyordu; diskografi kayboluyor, yalnız beğendiğin parçalar kalıyordu. Açık sayfa artık hep korunuyor.

## 0.5.12
- [duzelt] Beğenilerde arama her şeyi buluyor: Beğenilen şarkılarda şarkı ya da sanatçı arayınca eşleşmelerin yalnız bir kısmı çıkıyordu, çünkü yalnız ilk ~400 beğeni tam yükleniyordu. Artık bütün beğeniler yükleniyor, düet/feat sanatçıları da aranıyor ve "ş" ile "s" artık aynı harf sayılmıyor: "şam" yalnız Şam'ı, "sam" ikisini de buluyor.
- [soz] Sözle arama: Aramaya bir şarkının sözünden bir parça yazınca (üç kelime ya da daha fazla) şarkı çıkıyor, önce kendi kütüphanenden.
- [duzelt] Daha isabetli arama: Yazdığın sanatçının şarkıları önde, sonra beğendiklerin ve playlist'lerindekiler; alakasız sonuçlar ayıklanıyor.
- [sayfa] Sanatçı sayfası anında açılıyor: Spotify yoğunken sanatçı sayfası geç açılıyor, bazen yalnız ismi görünüyordu. Daha önce açtığın sayfalar artık hemen geliyor ve arkada tazeleniyor; eksik gelen sayfa kendiliğinden yeniden isteniyor.
- [telefon] Spotify Connect seçtiğin şarkıyı çalıyor: Telefondan arama ya da beğenilerden şarkı seçince bazen bambaşka, rastgele bir şarkı çalıyordu. Artık tam dokunduğun şarkı çalıyor.
- [hiz] Oyunda FPS düşmüyor: Oyun oynarken şarkı başlatınca oyunun FPS'i düşüyordu. Oyun açıkken Soundify kendi önceliğini düşürüyor (ses hiç takılmaz), söz eşleme gibi ağır işleri pencereye dönene kadar erteliyor.

## 0.5.11
- [hiz] Oyun açıkken en çok ~35 MB: Windows'ta League of Legends gibi bir oyun açıkken Soundify'ın belleği yine ~100 MB'a çıkabiliyordu; arayüzün boşaltması yalnız kare çizilirken çalışıyor, oyun sürerken kare neredeyse hiç çizilmediği için aradaki büyüme fark edilmiyordu. Artık ayrı bir bekçi pencereden bağımsız çalışıyor: Soundify arkadayken ya da oyunun altındayken bellek ~35 MB'ı geçerse birkaç saniye içinde boşaltılıyor. Öndeyken de hedef 40 MB'ın altına çekildi.
- [gorunum] Daraltılmış kenar çubuğunda başlık: Kenar çubuğu daraltılınca "SOUNDIFY" yazısı kenar çubuğuyla sayfanın sınırına taşıp iki renk arasında kalıyordu. Artık logo dar kenar çubuğunun tam ortasına kayıyor, yazı sığmayınca yumuşakça sönüyor.

## 0.5.10
- [hiz] Oyun açıkken bellek yine düşük: Windows'ta tam ekran oyunun (League of Legends gibi) altında kalan Soundify saniyede bir bütün sayfayı yeniden çiziyor, boşaltılan bellek oyun sürerken ~100 MB'a geri dönüyordu. Artık görünmezken arayüz hiç çizilmiyor, bellek oyun açılır açılmaz boşaltılıyor ve oyun sürdükçe sık sık yeniden boşaltılıyor; başka ekranda oyun açıkken de daha sık.
- [hiz] Daha az bellek: Bellek hedefleri macOS ve Linux'ta düşürüldü; pencere arkada kalınca görünmeyen kapaklar bırakılıyor ve boş bellek sisteme geri veriliyor. Linux'ta bellek artık sistem izleyicisindeki gibi ölçülüyor.
- [soz] Derinliği olan sözler: Söz sayfasında çalan satır tam boy ve net; diğer satırlar biraz küçük ve uzaklaştıkça odak dışına düşüyor. Satır değişince yenisi büyüyerek netleşiyor, söylenen kelime hafifçe yükselip parlıyor. Elle kaydırınca bütün satırlar net.
- [soz] Büyük oynatıcıdaki söz kartı yenilendi: Satır değişince eskisi yukarı kayıp küçülerek odak dışında söner; yenisi sıra sıra aşağıdan yaylanarak ve bulanıktan netleşerek gelir. Söylenen kelime parlar. Chill'deki ve mini oynatıcılardaki söz satırı da aynı.
- [sihir] Akışkan zemin duraklatınca da akıyor: Şarkı durunca zemin donmuyor, daha ağır akmaya devam ediyor; çalınca yumuşakça hızlanıyor. Parıltıdaki "piksel piksel" kareler gitti, desen büyütülürken de pürüzsüz.
- [gorunum] Windows başlık çubuğu: Ayrı siyah bir şerit değil artık; sayfanın rengi ve kenar çubuğu en üste kadar uzanıyor. "SOUNDIFY" yazısı uygulamanın bölüm başlıklarıyla aynı yazıda; pencere arkadayken yumuşakça sönüyor.
- [gorunum] Oynatıcı çubuğunda kapak rengi daha yumuşak: Şarkı değişince soldaki ışık yeni kapağın rengine tek, kesintisiz bir geçişle akıyor; araya griye dönüş ya da basamaklı renk atlaması girmiyor.

## 0.5.9
- [duzelt] Aynı şarkıyı art arda sıraya eklemek çalmayı kilitlemiyor: Bir Spotify şarkısını iki kez "sıradaki olarak çal"a ekleyince ikinci kopya Connect oynatıcısında "yükleniyor"da kalıyor, ses gelmiyor ve şarkı değişmiyordu. Artık aynı parça art arda gelince yerel oynatıcıda çalıyor.
- [duzelt] Takılan çalma kendini toparlıyor: Uygulama çalıyor görünürken ses akmazsa (ses çıkışı düştü, oynatıcı takıldı) birkaç saniyede fark ediliyor; ses çıkışı yeniden açılıyor, parça kaldığı yerden yeniden yükleniyor. Yeniden başlatmak gerekmiyor.
- [hiz] Sıradaki şarkı önceden hazır: "Sıradaki olarak çal" ya da "Sıraya ekle" ile eklenen şarkı hemen önceden yükleniyor; geçişte bekleme yok.
- [gorunum] Daha akıcı yükleniyor halkası: Oynat düğmesindeki halka kuyruğu sönerek uzayıp kısalıyor, yumuşakça belirip kayboluyor; hızlı başlayan şarkıda hiç yanıp sönmüyor.
- [gorunum] Coşku halkası doğallaştı: Güçlü vuruşlarda oynat düğmesinden su halkası gibi yumuşak halkalar açılıyor; yeni vuruş eskisini kesmiyor, üst üste akıyor.
- [gorunum] Kenar çubuğu daralınca trafik ışıkları ortada: macOS'ta üç düğme dar sütunun tam ortasında duruyor; Chill'de logo içerik kartının hizasında.
- [gorunum] Aydınlık temada beyaz logo: Chill'in logosu açık zeminde beyaz kare ve koyu işaretle.
- [gorunum] Lime temasında Lime simgesi: Lime seçiliyken Dock'taki uygulama simgesi sitedeki yeşil simgeye dönüyor.
- [duzelt] Büyük oynatıcının köşesindeki saydam kare gitti: Chill'de oynatıcı kartının renk bulutları yuvarlak köşenin dışına taşmıyor.

## 0.5.8
- [duzelt] Kadran kapakları görünüyor: Ana sayfadaki dar kadran plakaları koyu kapaklarda simsiyah kalıyordu; artık istasyonun ilk kapakları plakanın altında duruyor.
- [gorunum] Chill selam bandı kapağın renginde: Ana sayfanın üstündeki bant çalan kapağın kendi rengini alıyor; koyu kapaklarda çıkan bulanık mor ton gitti.

## 0.5.7
- [gorunum] Lime ana sayfada da yeşil: Ana sayfanın üstündeki ışık Lime temasında çalan kapağın rengi yerine temanın yeşiline döner; Lime artık ilk bakışta Gece'den ayrılıyor.

## 0.5.6
- [guncelle] Linux sürümü: Soundify artık Linux'ta da çalışıyor. AppImage kurulumsuz açılır ve kendini günceller; Debian, Ubuntu ve Mint için .deb paketi de var.
- [gorunum] Lime teması: Sitenin yeşil paleti uygulamada. Yeşile çalan yüzeyler, lime simgeler ve seçili menü, degradeli oynat düğmesi; Gece temasından artık açıkça ayrı.
- [sihir] Akışkan zemin geri döndü: Kapağın üç renginden ipeksi bir akış, müzikle hafifçe nefes alıyor. Hafif profilde de çalışıyor.
- [ses] Coşku modunda enstrüman efektleri: Melodi hüzmesi, basla gelen zemin ışığı, vokal halesi, hi-hat parıltıları ve şarkı sonunda kapanış ışığı. Yoğunluk ayarı: Sakin, Normal, Yoğun.
- [soz] Sözleri elle zamanlama yenilendi: Tepki süresi ve ses gecikmesi kendiliğinden düşülüyor; bitirince şarkı baştan çalar, bütün satırları birlikte erkene ya da geçe kaydırabilir, son dokunuşu geri alabilirsin.
- [soz] Söz kartı satır kesmiyor: Büyük oynatıcıdaki söz sığmazsa küçülür ya da iki satıra sarılır; dolma efekti kelime zamanlarıyla.
- [hiz] Listede ara ve çal: Playlist ya da albümde arama varken oynat ve karıştır yalnız bulunan parçaları çalar, Enter da çalar. Arama aksan duyarsız: "isik" Işık'ı, "beyonce" Beyoncé'yi bulur.
- [sihir] Yerel müzik: Müzik klasörünü ya da dosyayı pencereye bırak, kütüphaneye eklensin. Kütüphanede Klasör ekle düğmesi var.
- [gorunum] Chill Vibes: Oynat düğmeleri siyah; istersen Ayarlar → Chill Vibes'tan vurgu rengine çevir. Yeni Soundify vurgusu, sol üstte gerçek Soundify işareti, tek renkte vurgu.
- [sihir] Hextech mini oynatıcı yeniden çizildi; Klasik mini kenarlarda kapağın renginde coşku ışığı ve küçük boyda söz satırı gösteriyor.
- [duzelt] Düzeltmeler: Listede arayıp kaydırınca satırlar kaybolmuyor; arama sonucundaki kart ve tür hapı taşmıyor; parça girişleri listesinde adlar birbirine girmiyor; elle zamanlama telefonda taşmıyor.

## 0.5.5
- [baslangic] Bilgisayar açılınca Soundify: Ayarlar → Başlangıç. Oturum açıldığında uygulama kendiliğinden gelir; "Sessizce başla" ile pencereyi açmadan, arka planda hazır bekler (Windows'ta bildirim alanından, macOS'ta Dock'tan açılır).
- [devam] Kaldığın yerden devam: Açılışta son parça durduğu saniyeden kendiliğinden çalmaya başlar. Hesap bağlanana kadar bekler, bağlanmazsa sessizce vazgeçer.
- [sayfa] Açılış sayfası: Soundify'ın hangi sayfayla açılacağını seç — ana sayfa, kütüphane, beğenilenler, son çalınanlar, göz at ya da çalınıyor.
- [uyku] Çalarken bilgisayar uyumasın: Müzik sürerken sistem uykuya geçmiyor; ekran yine kararıyor, müzik durunca kilit bırakılıyor.

## 0.5.4
- [gorunum] Chill Vibes'ın kendi oynatıcısı: Ses kaydırıcısı ses simgesinin sağında hep açık, yanında sözler ve kuyruk düğmeleri. Kapak müzikle hafifçe nefes alıyor ve üstünde küçük bir ekolayzer oynuyor; oynat düğmesinin ışığı sesin gücüyle büyüyor, güçlü vuruşta dışa halka atıyor; ilerleme kapağın renginden siyaha akıyor ve ucu parlıyor. Şarkı değişince ad kayarak geliyor, uzun ad üzerine gelince kayıyor.
- [sihir] Chill büyük oynatıcısı: Açık, pastel bir dinleme odası. Büyük kapağın yanında canlı söz kartı (söz yoksa sıradaki), gri kare eylem düğmeleri ve degradeli oynat düğmesi var. Sözler, künye ve yorumlar sekmelerinde oda yumuşakça kapağın koyu rengine dönüyor.
- [ayar] Chill menüleri ve ayarları: Üç nokta menüleri beyaz, büyük köşeli kartlar; satırlardaki simge karoları üzerine gelince vurgu rengiyle doluyor. Ayarlarda seçili kategorinin kartı satırlar arasında kayıyor, anahtarlar vurgu degradesinde. İstatistikler kapak kolajlı afişle açılıyor.
- [gorunum] Chill'i kişiselleştir: Ayarlar → Görünüm → Chill Vibes (ya da üstteki üç nokta menüsü). Altı vurgu rengi (biri çalan kapaktan), pencere zemini, afişte kapak fotoğrafı/bulanık/renk, sağ sütunda sanatçılar ya da sıradaki, köşelerin yuvarlaklığı, sıkı tablo, canlı oynatıcı ve kapak ışıltısı. "Referansa döndür" hepsini sıfırlıyor.
- [duzelt] Coşku modu sesle gerçekten aynı anda: Aygıtın kendi çıkış gecikmesi artık macOS'tan okunuyor; Bluetooth kulaklıkta efektler 150–250 ms önde gidiyordu. Kapak ve ışık vuruşla aynı karede tepe yapıyor, davul dalgası doğrudan vuruştan açılıyor (yerleşik hoparlörde yaklaşık 100 ms geride kalıyorlardı). Uzun dinlemelerde ölçümün yavaşça kayması ve şarkı değişince sayılan sahte vuruş da giderildi.

## 0.5.3
- [duzelt] Coşku modu sesle aynı anda: Efektler bugüne dek sesin önünde gidiyordu. Ses kartının kuyruğunda bekleyen ses artık ölçülüyor ve görüntü tam o kadar geciktiriliyor; tampon derinliği cihazdan cihaza değiştiği için "bazen tutuyor, bazen tutmuyor" oluyordu. Bluetooth kulaklık gibi uygulamanın göremediği gecikmeler için Ayarlar → Görünüm'de "Coşku gecikmesi" var.
- [sihir] Parça girişleri: Telif yemesin diye ilk dakikası boş bırakılmış yüklemeler için, parça menüsünde "Girişi atla" → "Buradan başlat". O parça her çalışında oradan başlıyor. İşaretlediklerin Ayarlar → Çalma → "Parça girişleri"nde duruyor.
- [duzelt] Yenilikler kartı fare tekerleğiyle kayıyor: Kart egui'nin alan defterine yazılmadığından tekerlek ona hiç ulaşmıyordu; kaydırma çubuğu da yalnız tam üstüne gelince bir anda beliriyordu, artık yumuşakça açılıp kapanıyor. Aynı sorun diyaloglarda da vardı.
- [duzelt] Aynı playlist iki kez görünmüyor: Spotify'ın kök listesi bir playlist'i iki klasörde sayabiliyor, SoundCloud kütüphanesi aynı listeyi hem senin hem beğendiğin olarak verebiliyor. İkinci kopya servisten silinemediği için listede kalıyordu.
- [duzelt] Ayarlarda hizalanmayan satırlar: Vurgu rengindeki özel renk seçicisi ve Performans'taki "Oyunlarım" kutusu akış imlecini geri çekip sonraki satırı üstüne bindiriyordu. Özel renk artık hazır renklerle aynı yuvarlak göz. "Lisanslar ve teşekkürler" açılınca kartın devamı olarak çiziliyor, araya düşen köşesiz bir kutu olarak değil.
- [gorunum] Yeni zemin — Kum tepeleri: Büyük oynatıcıda akşam göğü, ufka inen güneş ve üst üste binen kum sırtları; renkler kapaktan geliyor. Kutup ışıkları, yıldızlar ve dalgalar kaldırıldı (eski seçimin kendiliğinden kum tepelerine geçiyor); iki fotoğraf da uygulamadan çıktığı için indirme küçüldü.

## 0.5.2
- [sihir] Chill Vibes referansa birebir: Pencere düzeni referansla aynı ölçülerde. Üstte beyaz çubuk, kare düğmeler ve kayan sekme hapı var; solda kapaklı "Son çalınanlar", ortada gri kart, sağda "Sık dinlediğin sanatçılar" ve pembe "Bugün" kartı, altta gri oynatıcı duruyor. Sütun yerleri de referanstaki gibi.
- [sihir] Kapak başlığın arkasında: Bir listeye girince o listenin kapak fotoğrafı dev başlığın hemen sağında net duruyor; kenarları kapağın bulanığına, solu başlığın arkasındaki pembe pusa eriyor. Fotoğrafın yeri başlığın uzunluğuna göre ayarlanıyor. Albümde ve sanatçıda da aynı.
- [sihir] Geçişler: Listeden listeye geçince eski kapak yenisine çapraz söner, başlık aşağıdan çıkar, tablo ardından solarak gelir. Tablo kaydırıldıkça afiş paralaksla ince bir şeride daralır, sütun başlıkları altına yapışır.
- [ses] Renkler çalan şarkıdan: Pencerenin pastel bulutları, oynatıcıdaki ışıltı ve alt kartın rengi çalan kapağın renginden geliyor; şarkı değişince yavaşça dönüyor.
- [duzelt] Afiş referanstaki gibi yalın: Yalnız üç nokta ve iğne kaldı. Karıştır, kapak değiştir ve listede ara üç nokta menüsünde; arama (⌘F) ve sıralama sütun başlıklarının sağında beliriyor. Oynatıcıda ses kaydırıcısı ses simgesinin üzerine gelince açılıyor.

## 0.5.0
- [sihir] Chill Vibes artık kendi uygulaması: Tema seçilince her sayfa kendine özgü çiziliyor. Çalma listesi referanstaki gibi kenardan kenara afişle (dev başlık, ışıltılı oynat düğmesi) ve buzlu tabloyla açılıyor; albüm ve sanatçıda kapak ya da portre afişin solunda duruyor.
- [sihir] Chill'de yeni ekranlar: Ana sayfa selam afişiyle (bugün ne kadar dinlediğin, sağda çalan şarkı) ve Göz at, Radyo, Podcast'ler, Senin için, Yenilikler kısa yollarıyla açılıyor. Kütüphane, Albümler, Sanatçılar, Diskografi, Arama, Radyo, Podcast'ler ve Kuyruk kapak kolajlı başlıklarla geliyor.
- [ses] Dinleme odası: Chill'de Şimdi çalıyor içerik kartıyla sağ sütunu birleştiriyor. Solda sahne (zeminler, coşku, sözler, yorumlar), sağda "Sıradaki" sütunu var; çift tıklayınca o parçaya atlıyor.
- [istatistik] Sağ sütun sayfaya göre değişiyor: Listede o listede en çok geçen sanatçılar, albümde sanatçının diğer yayınları, sanatçıda benzer sanatçılar gösteriliyor.
- [duzelt] Chill'de afişli başlık karıştır, kaydet, radyo, takip et ve kapak değiştir düğmelerini göstermiyordu; hepsi geri geldi.

## 0.4.2
- [hiz] Windows'ta bellek yine düşük: 0.3.7'de takılma olmasın diye bellek boşaltmayı fazla kısmıştım, Görev Yöneticisi'ndeki bellek bu yüzden yükselmişti. Artık Soundify arkadayken ya da gizliyken 30 saniyede bir, öndeyken de sınırı aşınca ve sen fareye/klavyeye 3 saniyedir dokunmuyorken boşaltılıyor; kaydırırken takılma olmuyor.
- [sihir] Kadran: Ana sayfanın tepesinde kendi dinleme geçmişinden kurulan istasyonlar: "3 yıl önce" ve yılın bu zamanı tanıştıkların, kayıt dışı yüklemeler, remiksler, en çok çaldıkların. Plakaya basınca istasyon çalmaya başlıyor; ağ ya da servis bağlantısı gerekmiyor.

## 0.4.1
- [sihir] Kısayol kartı: "?" tuşuna basınca bütün kısayollar (senin değiştirdiklerin dahil) tek kartta görünüyor.
- [ses] Aygıta göre ekolayzer: Hoparlör ve kulaklık için ayrı ekolayzer tutulabiliyor; çıkış değişince o aygıtın ayarı kendiliğinden geliyor (Ayarlar → Ekolayzer → "Aygıta göre hatırla").
- [duzelt] Kuyruğu temizlemek geri alınabiliyor: "Kuyruk temizlendi" bildiriminde "Geri al" var, parçalar eski sırasıyla dönüyor.

## 0.4.0
- [sihir] Eklentiler: Ayarlar → Eklentiler'de her biri tek anahtarla açılıyor. Kapalı olan hiç çalışmıyor; belleğe ve kare hızına etkisi sıfır.
- [sihir] Komut paleti (⌘K): Eylemler, sayfalar, ayar bölümleri, listeler ve temalar tek kutuda; yazdıkça süzülüyor (Türkçe harf duyarsız). Eşleşme yoksa "Ara: …" genel aramayı açıyor.
- [sihir] Discord durumu: Discord profilinde "Dinliyor: şarkı — sanatçı", kapak, geçen süre ve "Spotify'da aç" düğmesi görünüyor. Duraklatınca ve özel oturumda gizleniyor.
- [istatistik] Last.fm: Dinlediklerin Last.fm hesabına işleniyor (Spotify, SoundCloud ve yerel), çalarken "şimdi dinliyor" gösteriliyor. Ağ yoksa kuyrukta bekleyip sonra gönderiliyor; özel oturumda hiçbir şey gönderilmiyor.
- [ses] Sistem bildirimleri: Parça değişince bildirim geliyor; varsayılanı yalnız Soundify arkadayken.
- [soz] Masaüstü söz penceresi: Her şeyin üstünde duran küçük söz şeridinde söylenen kısım parlıyor. "Tıklama geçsin" açıkken oyunun üstünde fareyi yakalamıyor; ⌃⌥Y ile açılıp kapanıyor.
- [hiz] Genel kısayollar: Soundify öndeyken olmasa da (oyunda, tarayıcıda) ⌃⌥Boşluk çal/duraklat, ⌃⌥→/← sonraki/önceki, ⌃⌥↑/↓ ses, ⌃⌥L beğen.
- [sihir] Yayıncı kartı (OBS): OBS'e "Tarayıcı kaynağı" olarak eklenen saydam "şimdi çalıyor" kartı (http://127.0.0.1:47333/simdi). Yalnız bu bilgisayardan erişiliyor.

## 0.3.9
- [sihir] Yeni tema: Chill Vibes. Ayarlar → Görünüm'den seçiliyor. Şeftaliden lilaya giden degrade zeminin üstünde buzlu beyaz kartlar, mor-mavi vurgu ve siyah oynat düğmesi var.
- [sihir] Üstte sekmeler: Chill Vibes'ta gezinme üst çubukta (Ana sayfa / Çalma listeleri / Albümler / Sanatçılar). Yanında geniş bir arama kutusu, yenilikler zili ve ayarlar menüsü duruyor.
- [sihir] Kapaklı kenar çubuğu: Solda "Son çalınanlar" listesi büyük kapaklarla duruyor. Kapağın üstünde parça sayısı, çalan listede hoparlör işareti var; çift tıklayınca liste çalmaya başlıyor.
- [sihir] Afişli liste başı: Liste ve albüm sayfası kapaktan geniş bir afişle açılıyor. Üstünde dev başlık, sağda ışıltılı degrade oynat düğmesi, altta üç nokta ve sabitleme iğnesi var.
- [istatistik] Sağda dinleme kartı: En çok dinlediğin sanatçılar ve bugün ne kadar dinlediğin görünüyor; tek tıkla istatistiklere gidiliyor.
- [ses] Tam genişlik oynatıcı: Altta buzlu şerit; denetimlerin hemen yanında uzun bir ilerleme çubuğu var.

## 0.3.8
- [sihir] Tema altyapısı: Ayarlar → Görünüm'de temalar küçük önizlemeleriyle kart olarak duruyor: Otomatik (sistem koyuysa Gece, açıksa Gündüz), Gece, Gündüz ve kendi temaların.
- [sihir] Kendi temanı yap: "Bu temadan kopya" o anki temanın bütün renklerini düzenlenebilir bir dosyaya yazıyor. Renkleri değiştirip kaydedince Soundify değişikliği hemen uyguluyor. Dosyada pencere zemini için degrade, köşe yuvarlaklığı, yoğunluk ve gezinme biçimi de seçilebiliyor.
- [sihir] Vurgu rengi: Oynat düğmesi, ilerleme çubuğu ve seçili öğelerin rengi artık seçilebiliyor. Temanınki, 8 hazır renk, kendi seçtiğin renk ya da "Kapaktan" (çalan şarkının kapağının rengi) olabiliyor.
- [sihir] Yoğunluk: "Sıkı" seçilince parça satırları kısalıyor, ekrana daha çok şarkı sığıyor.
- [sihir] Ana sayfa rafları: Hangi rafların görüneceği ve sıraları Ayarlar → Görünüm'den değiştirilebiliyor.
- [sihir] Kısayolları değiştir: Ayarlar → Kısayollar'da her eylemin yanında "Değiştir" var, sonra basılan tuş o eylemin kısayolu oluyor. Tuş başka bir eylemdeyse oradan alınıyor ve bunu söylüyor; "Varsayılana dön" eski hale getiriyor.
- [ses] Ses adımı: Ses kısayollarının her basışta ne kadar değiştireceği seçilebiliyor (%5 / %10 / %20).
- [guncelle] Ayarları taşı: Görünüm, kısayollar, tema dosyaları ve tercihler tek dosyaya dışa aktarılıp başka bir bilgisayarda içe aktarılabiliyor. Hesaplar ve geçmiş bu dosyaya dahil değil.

## 0.3.7
- [hiz] Oyunda daha az yük: Müzik çalarken küçük "çalıyor" çubukları bütün pencereyi ekranın tazeleme hızında (144/240 Hz) yeniden çizdiriyordu. Artık çubuklar saniyede 30 kare, Soundify öndeyken en çok 60 kare, arkadayken 30 kare çiziyor.
- [hiz] Oyun algısı düzeldi: Soundify'ın ekranını kaplayan tam ekran Unity/Unreal oyunu artık doğru algılanıyor (Soundify neredeyse hiç çizmiyor). Windows'un "tam ekran oyun çalışıyor" bilgisi de kullanılıyor, Valve, GLFW/Minecraft, Riot ve GameMaker pencereleri tanınıyor. Soundify arkadayken Windows'ta verimlilik kipine (EcoQoS) geçiyor.
- [sihir] Yeni performans ayarları: Ayarlar → Performans'ta "Kare hızı" (30 / 60 / ekranın hızı), "Oyun kipi" (otomatik / her zaman / kapalı), algılanmayan pencereli oyunlar için "Oyunlarım" listesi ve köşede canlı "Kare göstergesi".
- [hiz] Takılmalar azaldı: Uzun listelerde süzme ve sıralama artık her karede yeniden yapılmıyor. Ayarlar veritabanına her karede gidilmiyor. Kenar çubuğu listeleri her karede kopyalanmıyor. Kuyruk sayfası yalnız görünen satırları çiziyor.
- [hiz] Görseller kareyi dondurmuyor: Plak ve gökyüzü fotoğrafları arka planda çözülüyor. Hızlı kaydırmada kapaklar tek karede değil, karelere yayılarak yükleniyor.
- [hiz] Ekran kartına daha hafif: Akışkan zemin yarım çözünürlükte çiziliyor (görünüşü aynı, maliyeti dörtte bir). Pencere arkadayken oynatıcının cam bulanıklığı saniyede 10 kez yenileniyor.
- [duzelt] Windows'ta bellek boşaltma takılması: Bellek boşaltma her 30 saniyede kısa donmalara yol açıyordu. Artık Soundify öndeyken bellek boşaltılmıyor, arkadayken de en çok 2 dakikada bir boşaltılıyor.
- [istatistik] Kare ölçümü günlükte: 5 dakikada bir `soundify.log`'a "kare:" satırı yazılıyor (saniyedeki kare, takılma sayısı, en uzun kare ve neyin yavaş olduğu). Oyunda takılma olursa bu satırları gönder.

## 0.3.6
- [ses] Coşku şarkıya kilitlendi: Efektler tek tek yakalanan vuruşlara değil, tempodan kurulan vuruş ızgarasına bağlı. Bir vuruş kaçsa ya da geç yakalansa da sahne şarkının nabzında kalıyor, seğirmiyor.
- [sihir] Her enstrüman kendi efekti: Davul kapaktan dalga açıyor, trampet sahneyi yanlamasına yalıyor, hi-hat tozu kıvılcımlandırıyor. Kapağı yalnız davul itiyor.
- [ses] Sahnenin rengi şarkının tonundan: Sesten 12 nota çıkarılıyor; baskın nota ışığın rengini belirliyor, akor değişince sahne de dönüyor.
- [soz] Sözle birlikte: Kelime zamanlı sözlerde söylenen her kelimede küçük bir dokunuş.
- [hiz] Parçanın karakteri: Vurmalı ve hızlı parçada ışıklar telaşlı, sakin parçada ağır akıyor; renk sıcaklığı da parçaya göre oturuyor.

## 0.3.5
- [sihir] Sıralama baştan yapıldı: "Sırala" artık ne seçtiğini gösteriyor ("Sanatçı · Z → A") ve sıralıyken yeşil yanıyor. Açılan panelde her ölçütün ne yaptığı yazıyor, yön ayrı bir seçiciyle değişiyor (önceden aynı seçeneğe yeniden tıklamak gerekiyordu). Yeni ölçütler: en çok dinlediğin ve son dinlediğin. Sıralama insan gibi: sayılar doğal sırada (2, 10'dan önce), Türkçe harfler yerinde (ç, c'den sonra), baştaki "The" ve noktalama yok sayılıyor, albümü olmayanlar sonda. "Listenin sırası"nda listenin nasıl sürükleneceği yazıyor; sürüklediğin sırayı oradan sıfırlayabilirsin. Telefonda da artık listenin başında "Sırala" var.
- [hiz] Sesten söz ayrı sürüm oldu: Soundify artık sesten sözsüz geliyor; ayarı, söz sayfasındaki düğmeleri ve arka planda dinleme tamamen çıktı. İsteyen GitHub'dan indirirken "SestenSoz" dosyasını seçer (Windows: Soundify-SestenSoz-Windows, Mac: Soundify-SestenSoz-Mac). Sade sürüme geçince eski eklentinin diskteki dosyaları (yüzlerce MB'lık model) silinir.
- [hiz] Windows'ta daha az bellek: 0.2.11'den beri Windows sürümü farklı bir derleyiciyle hazırlanıyor ve bellek ayırıcısı orada belleği fazla tutuyordu; Windows artık sistemin kendi ayırıcısını kullanıyor. Bellek hedefi Windows'ta düşürüldü (Dengeli 70 MB) ve Soundify arkadayken (başka pencere öndeyken) kullanmadığı belleği sisteme geri veriyor.

## 0.3.4
- [sihir] Yerel şarkı stüdyosu: Yerel dosyanın satır menüsünde artık "Düzenle" var: adını, sanatçısını, albümünü değiştir, kapağını seç. Değişiklikler dosyaya yazılmaz, yalnız Soundify'da görünür ve klasör yeniden taranınca kaybolmaz.
- [soz] Söz yapıştırma: Sözleri hiçbir kaynakta olmayan (ya da yanlış gelen) her parçaya artık elle söz yapıştırabilirsin; söz sayfasındaki menüden "Sözleri düzenle". Yapıştırılan söz bütün kaynakların önüne geçer, elle zamanlama ve sesten eşleme onunla da çalışır.
- [soz] Sözler artık kalıcı: Bulunan sözler cihazda saklanıyor; aynı şarkı bir daha açılınca ağdan çekilmeden geliyor (çevrimdışı da).
- [soz] Dosyanın içindeki sözler: Yerel dosyalarda etiketlere gömülü sözler (USLT) otomatik okunur.
- [soz] Yerel dosyalara sesten söz: Sesten söz eklentisi artık yerel dosyaları da dinleyip yazabiliyor (SoundCloud'la aynı akış).
- [sihir] Windows daha derli toplu: Pencerenin kendi gölgesi var (düz kart gibi durmuyordu) ve düşük DPI ekranlarda yazılar yarım punto destekle daha okunur.

## 0.3.3
- [sihir] Kütüphane son çalınana göre: Kütüphane ve kenar çubuğu artık en son çaldığın listeyi en üstte gösteriyor (varsayılan; sıralama menüsünden eskisi gibi alfabetik/parça sayısı/eklenme sırası seçilebilir, sabitlenenler yine hep önde).
- [sihir] Sıralama seçimi listeye kayıtlı: Bir listede seçtiğin sıralama (başlık, sanatçı, süre…) sayfadan çıkınca unutulmuyor; o listeye dönünce aynı sıra.
- [sihir] Kendi Spotify listende gerçek taşıma: Satırı sürükleyip bırakınca yeni sıra Spotify hesabına yazılıyor (telefonda da aynı sırayı görürsün).
- [sihir] Her listede özel sıra: Beğenilenler, SoundCloud/başkasının listeleri ve albümlerde de satırlar sürüklenerek sıralanabiliyor; bu sıra yalnız Soundify'da geçerli, sıralama menüsünden sıfırlanabilir.
- [duzelt] Arama hatası artık "sonuç yok" gibi görünmüyor; hata kendi mesajıyla ve "tekrar dene" ile çıkıyor.
- [duzelt] İngilizce arayüzde lisans listesi artık İngilizce.

## 0.3.2
- [sihir] Coşku modu müziği duyuyor: Efektler artık yalnız vuruşla değil, şarkının kendisiyle çalışıyor. Ses 30 banda ayrıştırılıyor: kick kenar karartmasını, hi-hat'ler toz zerrelerinin telaşını sürüyor; şarkının parlaklığı ışığın rengini seçiyor (bas ağırlıklı parça sıcak, tiz parça serin); ışıkların dolaşma hızı şarkının temposuna kilitli; trampet/efekt girişleri kısa parlamalar ekliyor.
- [sihir] Coşku sözleri de izliyor: Satır başladığında sahneye sıcak bir vuruş geliyor, vokal sürerken ışık ısınıyor, sözsüz köprülerde sahne toparlanıp nakaratta geri açılıyor (zamanlı sözü olan parçalarda).
- [sihir] Sanatçı sahneleri de dinliyor: Carti filminin greni ve çizikleri hi-hat'lerle sıklaşıyor, vokalde projektör ısınıyor; Thug bokeh'leri tempoyla yükselip vokalde parlıyor.
- [sihir] Animasyonlar doğallaştı: Bütün aç/kapa geçişleri (üzerine gelme, menüler, paneller) mekanik doğrusal eğriden yumuşak eğriye geçti; oynat düğmesine basınca ince bir halka açılıyor ve çalarken güçlü vuruşlarda düğme nabız tutuyor.

## 0.3.1
- [hiz] Oyundayken sesten söz beklemede: Sesten söz eklentisi her SoundCloud parçası inince hemen dinlemeye başlıyordu; oyun sırasında işlemciyi ve yüzlerce MB belleği bu yiyordu. Artık pencere arkadayken ya da tam ekran oyun açıkken dinleme bekler, Soundify öne gelince kaldığı yerden sürer (Ayarlar → Sözler'den kapatılabilir). Windows'ta dinleme süreci ayrıca verimlilik çekirdeklerine itilir.
- [hiz] SoundCloud parçaları bellekte tek kopya: İnen şarkı 0.2.11'den beri bellekte iki kopya tutuluyordu (şarkı başına 5-10 MB, uzun kayıtlarda onlarca MB); artık tek kopya.
- [hiz] Bellek günlüğe yazılır: Beş dakikada bir kullanım `soundify.log`'a düşer; oyun sırasında gerçek kullanım oradan görülebilir.
- [hiz] Pencereli oyunlar da algılanır: Unity/Unreal/Source tabanlı oyunlar tam ekran olmasa da öndeyken Soundify kare hızını kısar.
- [ses] Plak yenilendi: eski düşük çözünürlüklü, pikselli fotoğraf yerine 2048 px, ışık yıldızlı, mikro oluklu temiz bir plak görseli (büyük ekranda da keskin); karıştırma artık aynı sanatçıyı art arda getirmez.

## 0.3.0
- [hiz] Sözler akıcı: Sözlerin akışı ve kaydırması artık takılmıyor. "Hafif" bellek profilinde animasyonlar saniyede 30 yerine 60 karede; pencere öndeyken değilken de (yan ekranda sözleri izlerken) 60 kare. Oyun koruması aynı: tam ekran oyun varken kare yine kısılır.
- [hiz] Arkadayken daha az bellek: Windows'ta pencere bildirim alanına gizlenince ya da tam ekran oyunun altında kalınca kapaklar bırakılır ve boşalan bellek sisteme geri verilir; RAM öndeki oyuna kalır.
- [sihir] Coşku modu yenilendi: Dönen hüzmeler yerine konser ışığı gibi sahnede dolaşan yumuşak renkler; vuruşta kapak yaylı bir esnemeyle öne gelip oturur, kapaktan sis gibi bir dalga yayılır, bas kenarları derinleştirir, toz zerreleri sıcak havada yükselir gibi süzülür.
- [ses] Yeni plak görünümü: SoundCloud'daki gibi kapak plağın kılıfı; plak arkasından sağa taşar ve döner, çalmaya başlayınca biraz daha dışarı kayar.
- [soz] Sözlerde zaman ortalı: Satırın üzerine gelince solda çıkan zaman artık boşluğa tam ortalı.
- [istatistik] Spotify geçmişinin kapsamı: İçe aktarılan geçmiş kartı hangi tarih aralığını kapsadığını gösterir; paket yalnız son bir yılsa genişletilmiş geçmişi isteme bağlantısı çıkar.

## 0.2.13
- [telefon] Telefonda dokunuşlar yeniden çalışıyor: Sayfa biraz aşağı kaydırılınca bütün dokunuşlar kaydırma sanılıp yutuluyordu; playlist'te parça çalma, atlama, ileri sarma ve düğmeler çalışmıyordu.
- [telefon] Dokununca daha doğal tepki: Satır ve kartlar iOS gibi kısa bir gecikmeyle basılı görünür; kaydırmaya başlayan parmak altındaki satırı yakmaz.
- [hiz] Oyun oynarken FPS düşmüyor: Önde tam ekran oyun varken Soundify kendini gizli sayar, saniyede bir kare çizer; arkadayken kare hızı sınırı egui animasyonlarına da uygulanır, arayüz iş parçacığı oyuna yol verir.
- [sihir] Kapatınca bildirim alanına: "Kapatınca arka planda çal" açıkken pencere tamamen kaybolur (görev çubuğu ve Alt+Tab'da yok), müzik sürer; sağ alttaki simgeden aç, çal/duraklat, sonraki, önceki ya da çık.
- [duzelt] Medya tuşları pencere küçükken de: Sistemin "Şimdi çalıyor" bilgisi ve medya tuşları pencere küçültülmüş ya da gizliyken de güncel kalır.
- [sihir] Yeni başlık çubuğu: Windows'ta sol üstte uygulamanın kendi logosu ve daha okunaklı yazı.

## 0.2.12
- [sihir] Listede ara: Beğenilen şarkılarda ve albümlerde artık süzgeç kutusu var; ⌘F (Windows'ta Ctrl+F) açık listede arar, ⇧⌘F ya da / genel aramayı açar.
- [sihir] Orta tuşla kaydırma: Tarayıcıdaki gibi farenin orta tuşuna bas, imleci yukarı aşağı götür; liste o yöne akar. Basılı tutup sürükleyince bırakınca durur.
- [hiz] Klavyeyle gezinme: Home/End listenin başına ve sonuna, Page Up/Page Down bir ekran kaydırır.
- [duzelt] Sanatçı sayfaları takılmaz: Yanıt vermeyen istek artık sonsuza dek beklemiyor; 25 sn sonra "tekrar dene" çıkar. Spotify'ın yoğunluk (429) yanıtları kendiliğinden yeniden denenir.
- [duzelt] Doğru simgeler: Sıralama menüsünde her seçeneğin kendi simgesi var; arka plan, gizle/göster ve kuyruğa ekle menülerindeki karışık simgeler düzeldi.

## 0.2.11
- [duzelt] İleri sarma düzeldi: İlerleme çubuğuna tıklayınca parça baştan başlıyordu. İnmiş SoundCloud parçasında atlama artık o anın parçasından kurulur; atlama tutmazsa kendiliğinden bir kez daha denenir.
- [istatistik] Sıralar nasıl değişti: Parça, albüm ve sanatçı listelerinde önceki döneme göre ▲/▼ ve YENİ.
- [istatistik] Öne çıkanlar ve parmak izi: Aştığın dinleme eşikleri, en büyük keşfin, uzun aradan dönen sanatçı, tek şarkılık tutkun; beş ölçülü dinleme parmak izi radarı.
- [istatistik] Sanatçı yarışı: Yıl görünümünde ilk beş sanatçının ay ay sırası.
- [ses] Ekolayzer ayrıntılı: Çalan sesin canlı spektrumu, stereo genişliği, kulaklık crossfeed, kendi hazır ayarlarını kaydet.
- [ses] Atlama adımı: Klavye ve medya tuşlarıyla kaç saniye ileri/geri sarılacağını seç (5–30 sn).
- [telefon] Telefonda kaydırırken parça çalmaz: Listede kaydırma dokunuşu artık tıklama sayılmıyor; arama kutusu dokunulunca açılıyor, ses kesintisinden sonra çalma geri geliyor.

## 0.2.10
- [duzelt] Tuşlar hep çalışır: İleri/geri sarma, sonraki/önceki ve karıştırarak çal bazen hiçbir şey yapmıyordu; Spotify'ın bayat "başka cihazda çalıyor" bilgisi tuşları o cihaza kaçırıyordu. Connect yanıt vermezse parça artık bu cihazda çalar.
- [hiz] Oyunda FPS düşmez: Soundify arkadayken ekranı saniyede en çok 20, küçültülmüşken 1 kez çizer; önde açık oyuna ekran kartını bırakır.
- [soz] Zamansız sözler zamanlanır: Eşitleme menüsünden "Elle zamanla" (şarkıyla birlikte satırlara dokun) ya da SoundCloud'da "Sesten zamanla". Zamanlama kaydedilir, sonra satıra tıklayarak ince ayar yapılır.
- [guncelle] Sesten söz Windows'ta: Eklenti Windows'ta da kurulur; işlemcide düşük öncelikle çalışır, konsol penceresi açmaz.
- [hiz] Daha hızlı sesten yazım: Büyük modelle yazım üçte bir daha kısa sürer; şarkı geçilince "çözümlenemedi" hatası çıkmaz.

## 0.2.9
- [hiz] Sesten söz yazılırken akıcı: Söz çıkarma artık arka plan önceliğinde; işlem sürerken arayüzün kare hızı düşmüyor.
- [telefon] iPhone'da Spotify bağlanıyor: Oturum her seferinde reddediliyordu; artık açılıyor. Bağlanamazsa Ayarlar → Hesaplar'da Çıkış yap ile baştan denenebilir.
- [duzelt] Sonsuz yüklenme yok: Spotify ya da SoundCloud bağlı değilken podcastler, künye, yorumlar ve sanatçı sekmeleri dönüp durmuyor; sebebi yazıyor.
- [duzelt] Kuyruk sağlam: Kuyruktan çıkardığın şarkılar karıştırınca ya da uygulama yeniden açılınca geri gelmiyor.
- [ses] Liste bitince devam: Son şarkıda Sonraki'ye basınca otomatik oynatma benzer şarkılarla sürüyor.

## 0.2.8
- [hiz] Bilgisayarda hep masaüstü arayüzü: Pencereyi daralttığında telefon düzenine düşmüyor.
- [guncelle] Windows'ta kendi başlık şeridi: Solda logo ve ad, sağda pencere düğmeleri; uygulama sistem penceresi gibi duruyor.
- [ses] Coşku şarkıyı takip ediyor: Işık sesin basıyla nefes alıyor, her vuruşta kapaktan bir dalga açılıyor, arkada sahne hüzmeleri dönüyor.
- [sihir] Daha canlı gezinme: Kartların çal düğmesi ve şerit okları solarak gelip gidiyor, kartlar üzerine gelince yükseliyor, bağlantıların alt çizgisi açılıyor.
- [duzelt] Önbellek çubuğu yerli yerinde: Ayarlar → Depolama'da doluluk çubuğu satırın köşesinden kullanım yazısının altına taşındı.

## 0.2.7
- [soz] Sözler sesten: SoundCloud parçası dinlenir; sözü hiçbir yerde olmayanlar yazılır, bulunan sözler duyulan kelimelere oturtulur, başka şarkının sözü gelmişse düzeltilir. İsteğe bağlı eklenti: Ayarlar → Sesten söz.
- [hiz] Hafif ve isabetli: Önerilen model 195 MB, dinlerken ~400 MB bellek; satır eşlemede büyük modeli geçiyor. Sızıntıları daha iyi yazmak için büyük model (575 MB) ayrıca indirilebilir.
- [duzelt] İleri sarma düzeldi: SoundCloud'da atlayınca çubuk ve sözler başa dönmüyor; indirme sürerken de anında atlar.
- [sihir] Doğru sanatçı: Hayran hesaplarının yüklemeleri asıl sanatçıya yazılır; Spotify'da bulunan parçalar oradaki sanatçı ve sözleri alır.

## 0.2.6
- [istatistik] Çok daha ayrıntılı istatistikler: Alışkanlıkların (parça başına dinleme, atlananlar, oturumlar, en uzun oturum, gece ve hafta sonu payı), çeşitlilik ve tekrar şampiyonu, gün × saat haftalık ritim.
- [sihir] Her şeyi süz: İstatistikleri bir sanatçıya göre süz; bütün sıralamada ve her dinlemeyi tek tek gösteren listede ara, sırala, yalnız atlananları gör.
- [duzelt] SoundCloud daha dayanıklı: Çalarken "oturum kapandı" uyarıları kalktı; geçici hatalarda kendisi yeniden dener.
- [telefon] Telefonda istatistikler: Düzen telefona uygun; Spotify geçmişini dokunarak "Dosyalar"dan seç (zip de olur).
- [kilit] Kilit ekranında beğen: Çalan parçayı kilit ekranından beğenilere ekle.
- [hiz] Kaydırınca üst çubuk: Sayfa kayınca üst çubuğa zemin gelir; telefonda büyük başlık küçülür.

## 0.2.5
- [soz] Sesten söz: Sözleri bulunamayan SoundCloud parçalarında sözler sesten yazılır ve eşlenir (isteğe bağlı eklenti).
- [telefon] iPhone'da Spotify girişi düzeldi: Giriş Apple'ın güvenli giriş penceresinde açılır.
- [guncelle] Windows kurulumu yenilendi: Koyu temalı, Soundify'a özel kurulum ekranı.

## 0.2.4
- [telefon] Telefon sürümü: Masaüstü tasarımın telefon hali; alt sekmeler, tam ekran oynatıcı, dokunsal geri bildirim.
- [guvenlik] İmzalı güncellemeler: Güncellemeler indirildikten sonra imzası doğrulanır.
