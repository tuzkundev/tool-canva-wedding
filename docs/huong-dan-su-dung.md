# Hướng dẫn sử dụng công cụ điền thiệp cưới Canva

Công cụ này là một app macOS (viết bằng Rust), cài từ một file `CanvaWedding.dmg`, không cần cài Node hay gõ lệnh. Mỗi đơn mở trong một tab riêng, nhiều đơn chạy cùng lúc được. Mỗi đơn, bạn dán link template Canva, dán nội dung khách gửi và kéo thả ảnh. Công cụ dùng Gemini để đọc nội dung và phân loại ảnh, tự tính ngày âm lịch, rồi tạo một hoặc hai design mới trong Canva. Template gốc không bao giờ bị sửa. Việc xuất MP4 và chia sẻ link bạn tự làm trong Canva như bình thường.

## 1. Cài đặt một lần

### 1.1. Chuẩn bị tài khoản Canva

1. Bật xác thực hai lớp (MFA) cho tài khoản Canva. Canva bắt buộc điều này mới cho dùng API. Tìm mục xác thực hai lớp trong phần cài đặt tài khoản Canva (Settings), hoặc xem bài trợ giúp "Login verification" của Canva.
2. Mở [Canva Developer Portal](https://www.canva.com/developers/apps) và tạo một app mới. Với gói Teams, chọn loại **Public**, tức người dùng đăng nhập Canva để cấp quyền. Loại Private chỉ dành cho gói Enterprise. Không chọn loại "No Canva sign-in required" (service app), vì loại này phải mua gói credit. App để ở trạng thái bản nháp (draft) là được, không cần gửi Canva duyệt, vì chỉ mình bạn dùng.
3. Trong app vừa tạo, vào **Outside Canva**:
   - **Configuration > Integration methods**: bật cả **Canva REST APIs** và **Canva MCP**. Canva MCP cần cho chế độ không gắn nhãn (mục 2b).
   - **Configuration > Scopes**: bật `design:content` (Read và Write), `design:meta` (Read), `asset` (Read và Write), `profile` (Read).
   - **Redirect URLs**: ở **URL 1**, nhập đúng `http://127.0.0.1:3210/oauth/redirect`.
   - Không cần bật **Return navigation**.
4. Vào **Credentials** (hoặc **Overview**), copy **Client ID**, bấm **Generate secret** rồi copy **Client secret**. Secret chỉ hiện một lần, nếu mất thì tạo lại.

### 1.2. Lấy API key Gemini

Vào Google AI Studio, chọn **Get API key**. Bạn đang dùng gói miễn phí. Theo điều khoản của Google, dữ liệu gửi lên ở gói miễn phí có thể được dùng để cải thiện sản phẩm của họ. Gói miễn phí cũng có giới hạn số lượt gọi, nên nếu gặp lỗi hết lượt, hãy đợi khoảng một phút rồi thử lại.

### 1.2b. (Tuỳ chọn) Bật tự tải ảnh từ Google Drive

Khi khách gửi ảnh qua link thư mục Google Drive, công cụ tự tải ảnh về, kể cả ảnh trong thư mục con (tối đa 3 cấp và 100 ảnh). Việc này cần một API key có bật **Google Drive API**. Key này chỉ đọc được file đã chia sẻ công khai, không truy cập được Drive riêng của bạn.

Lưu ý: khi thử thật (29/11/2026), Drive API từ chối key tạo từ Google AI Studio với lỗi "API keys are not supported by this API". Vì vậy nên dùng **Cách 2** (key riêng tạo trong Google Cloud Console). Cách 1 chỉ dùng được nếu key Gemini của bạn là key Google Cloud thông thường.

**Cách 1: dùng chung key Gemini**

1. Mở Google AI Studio, vào trang **API keys**. Ở dòng key đang dùng, ghi lại tên **project** của key.
2. Mở Google Cloud Console (`console.cloud.google.com`) bằng cùng tài khoản Google. Ở thanh trên cùng, bấm ô chọn project và chọn đúng project vừa ghi.
3. Vào **APIs & Services > Library**, tìm **Google Drive API**, bấm vào rồi bấm **Enable**.
4. Vào **APIs & Services > Credentials**, bấm vào key Gemini. Xem mục **API restrictions**:
   - Nếu là **Don't restrict key** thì không cần làm gì thêm.
   - Nếu là **Restrict key**, mở danh sách, tích thêm **Google Drive API**, giữ nguyên các API đang có, rồi bấm **Save**.
5. Để trống `GOOGLE_DRIVE_API_KEY` trong `.env` (file dùng khi build app, mục 1.3). Công cụ sẽ dùng luôn `GEMINI_API_KEY`.

**Cách 2: tạo key riêng chỉ cho Drive (khuyên dùng)**

1. Làm bước 2 và 3 ở trên để bật Google Drive API. Có thể dùng project bất kỳ.
2. Vào **APIs & Services > Credentials**, bấm **Create credentials > API key**.
3. Bấm vào key vừa tạo. Ở **API restrictions**, chọn **Restrict key** và chỉ tích **Google Drive API**, rồi bấm **Save**.
4. Copy key, dán vào dòng `GOOGLE_DRIVE_API_KEY=` trong file `.env`. Không gửi key cho người khác.

**Kiểm tra:** build lại app (mục 1.3), mở app, dán link form hoặc link thư mục Drive của một đơn vào ô nội dung, không chọn ảnh, rồi bấm **Đọc nội dung & chọn ảnh**. Thành công thì phần xem lại hiện "Đã tự tải N ảnh từ link Google Drive". Các lỗi thường gặp:

| Thông báo | Cách sửa |
|---|---|
| "Drive API has not been used in project…" hoặc "…is disabled" | Chưa bật Google Drive API, hoặc bật nhầm project. Làm lại bước 2 và 3. Sau khi bật, đợi vài phút rồi thử lại. |
| "Requests to this API … are blocked" | Key bị giới hạn API. Làm bước 4 của cách 1. |
| "Không tìm thấy thư mục/ảnh trên Google Drive…" | Thư mục của khách chưa chia sẻ công khai. Nhờ khách đổi quyền chia sẻ thành "Bất kỳ ai có đường liên kết", hoặc tự tải ảnh về rồi kéo thả. |

Link Google Photos không tải tự động được, vì Google Photos không dùng Drive API.

### 1.3. Build app (chỉ người giữ code làm)

Các key được đóng gói vào app lúc build, nên chỉ máy của người giữ code cần file `.env`. Cộng sự chỉ nhận file `.dmg`.

1. Cài Rust (`rustup`) và Xcode. Thêm target Intel một lần: `rustup target add x86_64-apple-darwin`.
2. Tạo `.env` từ mẫu: `cp .env.example .env`, rồi điền `CANVA_CLIENT_ID`, `CANVA_CLIENT_SECRET`, `GEMINI_API_KEY`, và (để dùng chung mẫu) `CLOUDFLARE_KV_TOKEN` ở mục 1.5. File này chỉ nằm trên máy bạn và không được đưa lên git.
3. Chạy `scripts/build-dmg.sh`. Kết quả là `dist/CanvaWedding.dmg`, chạy được trên Mac chip Apple và chip Intel. Muốn build nhanh chỉ cho chip Apple: `ARCHS=aarch64 scripts/build-dmg.sh`.
4. Gửi file `.dmg` cho cộng sự qua Zalo hoặc Google Drive. **Không** đưa file này lên GitHub: repo đang public và ai có file app cũng lấy được key bên trong. Khi có người nghỉ, hãy đổi key rồi build lại.

Nếu build báo lỗi `tapi error: malformed file ... unknown architecture`, đó là do SDK macOS mới của Command Line Tools. Repo đã trỏ sẵn sang SDK 26.5 của Xcode trong `.cargo/config.toml`; nếu máy bạn có SDK khác, sửa đường dẫn đó hoặc đặt biến `SDKROOT`.

### 1.4. Cài app và kết nối Canva

1. Mở `CanvaWedding.dmg`, kéo **CanvaWedding** vào thư mục **Applications**.
2. Mở app lần đầu: macOS sẽ chặn vì app không ký với Apple. Vào **Cài đặt hệ thống → Quyền riêng tư & Bảo mật**, kéo xuống, bấm **Vẫn mở**, rồi xác nhận. Chỉ cần làm một lần.
3. Bấm **Kết nối Canva** trên thanh trên cùng. Trình duyệt mở trang của Canva; đăng nhập **tài khoản Canva chung của nhóm** và bấm **Allow**. Thấy trang "Đã kết nối Canva, quay lại app" là xong. Mỗi máy làm việc này một lần.
4. Nếu macOS hỏi quyền gửi thông báo, chọn **Cho phép**, để nhận thông báo khi đơn đọc xong, điền xong hoặc gặp lỗi.

App nhận phản hồi đăng nhập ở `http://127.0.0.1:3210/oauth/redirect`, nên Redirect URL trong Developer Portal (mục 1.1) giữ nguyên. Không chạy chương trình nào khác chiếm cổng 3210 lúc bấm Kết nối Canva.

### 1.5. Dùng chung mẫu đã duyệt (Cloudflare KV)

Mẫu đã duyệt ở Quản lý mẫu được lưu trên Cloudflare Workers KV (gói miễn phí), nên duyệt ở máy nào thì mọi máy đều thấy. Namespace `canva-wedding-templates` đã được tạo sẵn bằng wrangler; app chỉ cần một API token:

1. Đăng nhập dash.cloudflare.com, vào **My Profile → API Tokens → Create Token → Create Custom Token**.
2. **Permissions**: chọn **Account · Workers KV Storage · Edit**. **Account Resources**: chọn đúng tài khoản của bạn. Bấm **Continue to summary → Create Token**.
3. Copy token, dán vào dòng `CLOUDFLARE_KV_TOKEN=` trong `.env`, rồi build lại app (mục 1.3).

Thanh trên cùng của app hiện **Mẫu dùng chung: Bật** khi token hoạt động. Nếu hiện **Chỉ trên máy này**, app vẫn chạy bình thường nhưng mẫu chỉ lưu trên máy đó. Lần đầu bật, app tự đưa các mẫu đã duyệt trên máy lên KV.

## 2. Hai cách dùng template

Công cụ tự chọn cách theo từng template: template có nhãn Data field thì dùng **cách gắn nhãn** (mục 2a), template chưa có nhãn nào thì dùng **chế độ không gắn nhãn** (mục 2b). Dán link là app tự kiểm tra và cho biết template đang dùng cách nào.

### 2b. Chế độ không gắn nhãn

Không cần chuẩn bị gì cho template. Khi đọc đơn, công cụ:

1. Đọc toàn bộ chữ và ảnh của template qua Canva MCP (chỉ đọc, template gốc không bị sửa).
2. AI xem chữ mẫu, ví dụ "Queendy & Linda", "21.12.2026", "White Palace", rồi quyết định chữ mới cho từng ô theo đúng kiểu của chữ mẫu: cùng định dạng ngày, chỉ tên gọi nếu mẫu chỉ có tên gọi. Chữ điền vào luôn là tiếng Việt có dấu đầy đủ, kể cả khi chữ mẫu viết không dấu. Nếu font của ô đó không hỗ trợ dấu, chữ có thể hiển thị lỗi và cần đổi font trong Canva. Thứ trong tuần và ngày âm do code tính.
3. AI xem từng ảnh trong template để phân biệt ảnh cưới mẫu (thay bằng ảnh khách) với ảnh trang trí (giữ nguyên), kể cả ảnh đặt trong khung (Frames) và lưới ảnh. Một ảnh mẫu dùng ở nhiều chỗ sẽ được thay bằng cùng một ảnh khách.
   - **Ảnh được chọn theo tone màu.** Công cụ xuất các trang có ảnh, đo tone của ảnh mẫu đúng như đang hiển thị trên thiệp (đen trắng hay màu, sáng hay tối, ấm hay lạnh, độ rực màu), rồi đặt vào mỗi vị trí ảnh khách có tone gần nhất. Bộ ảnh và điểm đẹp chỉ dùng khi các ảnh hợp tone ngang nhau. Ảnh khách không bao giờ bị chỉnh màu.
   - Phải đo trên thiệp chứ không đo ảnh gốc, vì người thiết kế hay áp filter (ví dụ đen trắng) lên ảnh mẫu, và filter đó **không được giữ** khi thay ảnh: ảnh khách hiện đúng màu gốc của nó.
   - Vị trí không có ảnh nào đủ hợp tone vẫn nhận ảnh gần nhất, nhưng có **viền đỏ "Lệch tone"**. Bấm vào ô đó, kho ảnh sẽ xếp ảnh hợp tone nhất lên đầu (chấm xanh: hợp tone, chấm đỏ: lệch).
4. Khi bạn bấm **Điền vào Canva**, công cụ sao chép template thành bản mới cho từng bản (nhà gái, nhà trai), thay chữ và ảnh rồi lưu. Font, cỡ chữ và màu giữ nguyên.

Ở màn hình xem lại, tên mỗi ô là chữ mẫu đang có. Ô để trống sẽ giữ nguyên chữ mẫu. Ô tô vàng là ô vẫn chứa thông tin của cặp mẫu (ngày cụ thể, email, số điện thoại, đoạn câu chuyện dài) mà khách không gửi nội dung thay thế: hãy điền hoặc sửa tay sau.

Giới hạn của chế độ này:

- Nhạc YouTube và bộ đếm ngược nhúng không sửa được qua API. Công cụ cảnh báo để bạn đổi tay, đặc biệt là bộ đếm ngược vẫn đếm tới ngày của mẫu.
- Một số phần tử Canva chưa cho đọc (ví dụ lưới ảnh, GIF) được báo là "chưa cho công cụ đọc", cần kiểm tra tay.
- Trang dạng responsive chưa được hỗ trợ.
- Ảnh xem trước của thiệp trong Canva có thể mất vài phút mới cập nhật. Mở thiệp ra sẽ thấy nội dung mới.
- Với mẫu chưa duyệt, AI đoán theo chữ mẫu nên có thể nhầm khi template có nhiều ô giống nhau. Hãy duyệt mẫu (mục 2c) và luôn xem lại trước khi bấm Điền.

### 2c. Quản lý mẫu: duyệt bản đồ ô chữ một lần cho mỗi mẫu

Với mẫu dùng lại nhiều, hãy duyệt "bản đồ ô chữ" một lần ở trang **Quản lý mẫu** (nút trên thanh trên cùng của app). Sau đó mọi đơn dùng mẫu này điền đúng ô, đúng kiểu chữ, và cùng một nội dung luôn cho ra cùng một chữ.

1. Dán link mẫu, bấm **AI đề xuất** (khoảng 15–60 giây). Mỗi ô chữ nhận một cách xử lý:
   - **Điền theo khuôn:** ô có tên, ngày, giờ, địa điểm. Khuôn là chữ mẫu với các chỗ trống, ví dụ `Đám cưới của \n{bride_name|last2} & {groom_name|last2}` hay `{ceremony_solar_date|weekday}, {ceremony_solar_date|DD.MM.YYYY}`. Dùng ô **+ Chèn trường…** để thêm chỗ trống. Bộ lọc: `last1`/`last2` (tên gọi 1 hoặc 2 chữ), `upper`, `lower`, `title`, `weekday` (thứ), `lunar`, `lunar_dm`, `lunar_day`, `lunar_month`, `lunar_year` (ngày âm do code tính), hoặc định dạng ngày viết bằng `D DD M MM YY YYYY`. `{ceremony_name}` tự thành "Lễ Vu Quy" ở bản nhà gái và "Lễ Thành Hôn" ở bản còn lại.
   - **Giữ nguyên:** tiêu đề, câu trang trí.
   - **AI viết lại mỗi đơn:** đoạn văn dài có lồng thông tin riêng (lời mời, câu chuyện).
   - **Sửa tay mỗi đơn:** thông tin khách thường không gửi (email, số điện thoại).
2. Kiểm tra từng ô "Điền theo khuôn". Công cụ dựng lại chữ mẫu từ khuôn bằng thông tin của cặp mẫu: **✓** là khớp; **△/✗** là khuôn có thể sai (nhầm cô dâu với chú rể, sai định dạng ngày) hoặc phần chữ cố định đang không dấu. Dòng "Ví dụ" cho thấy ô đó trông thế nào với một cặp đôi tên dài. AI thường nhầm vài ô; công cụ tự sửa những ô mà nó chứng minh được là đúng (khuôn mới dựng lại đúng chữ mẫu).
3. Bấm **Duyệt bản đồ**. Bản đồ được lưu lên Cloudflare KV cho cả nhóm (mục 1.5), kèm một bản sao trên máy ở `~/Library/Application Support/CanvaWedding/templates/`.

Khi tạo đơn, khung bên phải màn xem lại cho biết mẫu **đã duyệt**, **chưa duyệt** (AI tự đoán như cũ), hay **đã đổi, cần duyệt lại**. Đổi chữ hoặc thêm, bớt ô chữ của mẫu trong Canva thì bản đồ cũ không còn được dùng: mở Quản lý mẫu, bấm **AI đề xuất** lại rồi duyệt.

## 2a. Gắn nhãn cho template, mỗi template làm một lần

Trong Canva, mở template, chọn **Apps**, tìm **Bulk Create**, chọn **Labels**. Sau đó chọn từng phần tử và thêm **Data field** với tên theo quy ước dưới đây.

### Ô chữ

Tên nhãn nên rõ nghĩa bằng tiếng Anh để AI hiểu đúng. Gợi ý:

| Nhãn | Nội dung |
|---|---|
| `bride_name` | Tên cô dâu |
| `groom_name` | Tên chú rể |
| `bride_parents` | Tên bố mẹ cô dâu |
| `groom_parents` | Tên bố mẹ chú rể |
| `solar_date` | Ngày cưới dương lịch |
| `lunar_date` | Ngày âm lịch, **do công cụ tự tính** từ `solar_date` |
| `time` | Giờ tổ chức |
| `venue` | Địa điểm |
| `venue_address` | Địa chỉ địa điểm |

Với thiệp online có cả lễ và tiệc (theo form của bạn), nên dùng nhóm nhãn sau. AI hiểu `ceremony` là lễ thành hôn hoặc lễ vu quy, `party` là tiệc cưới hoặc ăn cỗ, `map` là link Google Maps:

| Nhãn | Nội dung |
|---|---|
| `groom_father`, `groom_mother` | Bố, mẹ chú rể |
| `bride_father`, `bride_mother` | Bố, mẹ cô dâu |
| `ceremony_time`, `ceremony_solar_date`, `ceremony_lunar_date` | Giờ và ngày của lễ |
| `ceremony_venue`, `ceremony_address`, `ceremony_map_link` | Nơi tổ chức lễ |
| `party_time`, `party_solar_date`, `party_lunar_date` | Giờ và ngày đãi tiệc |
| `party_venue`, `party_address`, `party_map_link` | Nơi đãi tiệc |
| `love_story` | Câu chuyện tình yêu |

Bạn có thể thêm nhãn khác, ví dụ `invitation_message`. Quy tắc riêng cho ngày âm lịch: nhãn nào có chữ `lunar` sẽ được tính từ nhãn cùng tên nhưng thay `lunar` bằng `solar`. Ví dụ `party_lunar_date` được tính từ `party_solar_date`. Công cụ dùng lịch âm Việt Nam (múi giờ UTC+7). Ngày âm có dạng "ngày 12 tháng 11 năm Bính Ngọ".

### Ô ảnh

Đặt tên theo mẫu `sNN_photo_M`, trong đó `NN` là số slide (trang) và `M` là thứ tự ảnh trong slide:

- `s01_photo_1`, `s01_photo_2`: slide 1, ảnh 1 và ảnh 2
- `s03_photo_1`: slide 3, ảnh 1

Bạn có thể thêm hậu tố để công cụ ưu tiên đúng hướng ảnh: `_doc` cho ảnh dọc, `_ngang` cho ảnh ngang. Ví dụ `s02_photo_1_doc`.

Sau khi gắn nhãn xong, dán link template vào app (app tự kiểm tra, hoặc bấm **Kiểm tra**) để xem công cụ đọc được những ô nào và có ô nào sai quy ước không.

## 3. Làm một đơn

Mỗi đơn là một tab ở hàng trên cùng. Bấm **+ Đơn mới** để mở thêm tab; các đơn chạy song song, không phải chờ nhau. Trên mỗi tab hiện tên cặp đôi và trạng thái: `⟳ <bước đang chạy>`, `✓ Chờ xem lại`, `✓ Đã điền Canva` hoặc `⚠ Lỗi`. Chấm ● nghĩa là tab đó có kết quả mới từ lúc bạn xem lần cuối. Khi một đơn đọc xong, điền xong hoặc gặp lỗi, macOS hiện thông báo; các bước nhỏ chỉ cập nhật trên tab.

1. Dán link template. App tự kiểm tra link ngay khi bạn dán hoặc sửa (nút **Kiểm tra** để kiểm tra lại). (link trên thanh địa chỉ khi mở design trong Canva).
2. Dán nội dung khách gửi. Có bốn cách:
   - **Khách điền form Google Sheet:** dán link sheet. Công cụ tự tải form về và đọc theo từng cột: cột Nhà trai cho bản nhà trai, cột Nhà gái cho bản nhà gái. Thông tin chỉ ghi ở một cột nhưng là của chung (tên cô dâu, chú rể) thì dùng cho cả hai bản. Sheet phải bật chia sẻ "Bất kỳ ai có đường liên kết đều có thể xem". Có thể viết thêm ghi chú bên dưới link.
   - **Khách gửi form dạng file PDF** (thường là chính form Google Sheet xuất ra PDF, kể cả bản in rồi scan): bấm **Tải form PDF** dưới ô nội dung, hoặc kéo thả file PDF vào bước 1. Sau khoảng 10–30 giây, AI chép bảng trong PDF vào ô nội dung theo đúng dạng của form Google Sheet (mỗi dòng của form là một khối, mỗi cột Nhà trai/Nhà gái là một gạch đầu dòng), dưới dòng "Dữ liệu form của khách từ file PDF…". Bạn kiểm tra và sửa chữ ngay trong ô đó, rồi làm tiếp như form Google Sheet: cột Nhà trai cho bản nhà trai, cột Nhà gái cho bản nhà gái. File tối đa 20 MB.
   - **Không có form:** dán tin nhắn Zalo/Messenger như bình thường.
   - **Khách gửi ảnh thiệp giấy:** trong ô **Khách gửi ảnh thiệp giấy?**, bấm **Đọc ảnh thiệp** hoặc kéo thả ảnh vào khung đó. Có thể chọn nhiều ảnh của cùng một thiệp (mặt trước, mặt sau), tối đa 6 ảnh. Sau khoảng 10–30 giây, AI liệt kê từng thông tin đọc được (tên cô dâu, chú rể, bố mẹ, ngày, giờ, địa điểm). Bỏ tích những mục không muốn dùng, rồi bấm **Thêm N mục vào nội dung**. Các mục được chép vào ô nội dung dưới dòng "Thông tin từ thiệp giấy:", nên bạn sửa chữ đọc sai ngay trong ô đó, hoặc dùng chung với link form và tin nhắn. Ảnh thiệp chỉ dùng để đọc chữ, không được lưu lại và không đưa vào kho ảnh của thiệp.
3. Ảnh khách gửi:
   - Nếu nội dung (tin nhắn hoặc form) có link thư mục Google Drive, bạn không cần chọn ảnh. Công cụ tự tải tối đa 100 ảnh từ link.
   - Nếu không có link, hoặc link không tải được, hãy kéo thả ảnh vào. Gửi dư cũng được.
   - Nếu bạn đã chọn ảnh, công cụ chỉ dùng ảnh bạn chọn và bỏ qua link.
4. Ở mục **Thiệp cần tạo**, chọn thiệp của nhà nào:
   - **Nhà trai** hoặc **Nhà gái**: tích một nhà để tạo thiệp của nhà đó, tích cả hai để tạo 2 thiệp trong một lần chạy. Khi form (Google Sheet hoặc PDF) có cột Nhà trai và cột Nhà gái, mỗi thiệp chỉ đọc cột của nhà mình: ngày, giờ, địa điểm, timeline, câu chuyện của nhà kia không được đưa cho AI, nên không thể bị điền lẫn. Các dòng dùng chung vẫn được đọc cho cả hai thiệp: dòng khách chỉ ghi ở một cột (tên cô dâu, tên chú rể, link ảnh) và dòng tên bố mẹ (cột Nhà trai là bố mẹ chú rể, cột Nhà gái là bố mẹ cô dâu, thiệp nào cũng in cả hai bên).
   - **Bản chung**: một thiệp cho đơn không chia nhà, ví dụ khách nhắn tin một lễ chung. Nếu chọn Bản chung cho form có hai cột, AI đọc cả hai cột và màn xem lại sẽ nhắc bạn quay lại chọn nhà.
5. Bấm **Đọc nội dung & chọn ảnh**, rồi đợi khoảng 30–90 giây. Trong lúc chờ, tab hiện danh sách từng bước: ✓ đã xong (kèm thời gian), ⟳ đang chạy (kèm tiến độ như 18/40), · chưa tới, "bỏ qua" cho bước không cần. Khi cả nhóm dùng nhiều, Gemini gói miễn phí có thể hết lượt: bước đó hiện "đang chờ lượt Gemini Ns" và app tự chạy tiếp, không cần bấm lại. Trong lúc đó bạn có thể chuyển sang tab khác làm đơn khác.
6. Xem lại kết quả. Ở đầu phần xem lại, công cụ có thể hiện hai loại nhắc nhở:
   - **Cần kiểm tra lại với khách:** khi ngày âm khách tự ghi, ví dụ "18/12/2026 (11/11 Bính Ngọ)", không khớp với lịch âm Việt Nam. Thiệp luôn dùng ngày âm do công cụ tính, nhưng bạn nên hỏi lại khách xem ngày dương có đúng không.
   - **Nguồn ảnh:** báo số ảnh đã tự tải từ Google Drive. Nếu chưa có ảnh nào (không có link, hoặc link Google Photos), công cụ nhắc bạn kéo thả ảnh vào rồi bấm đọc lại.

   Sau đó kiểm tra các phần sau:
   - Sửa trực tiếp các ô chữ. Ô tô màu vàng là ô chưa có dữ liệu.
   - Ảnh đã được xếp theo theme: ảnh cùng bộ nằm chung một slide, hết bộ này mới sang bộ khác, ảnh dư của một bộ chuyển sang slide sau. Nếu có nhiều ảnh hơn số ô, công cụ chia số ô cho các bộ theo tỉ lệ số ảnh của từng bộ (bộ nhiều ảnh được nhiều ô hơn), và trong mỗi bộ giữ những ảnh đẹp nhất. Nhờ vậy thiệp có đủ các bộ trang phục.
   - Muốn đổi ảnh: bấm vào ô ảnh, rồi bấm ảnh muốn đặt vào trong kho ảnh, hoặc kéo ảnh từ kho thả vào ô.
7. Bấm **Điền vào Canva**. Công cụ trả về link design mới cho từng bản, kèm danh sách:
   - ô chữ chưa có dữ liệu (Canva giữ chữ mẫu của template),
   - thông tin khách gửi mà template không có ô để điền,
   - ô ảnh còn trống,
   - ảnh không dùng đến.
   Ở chế độ không gắn nhãn, công cụ còn **kiểm tra chữ sau khi điền**: ô không điền được, và ô mà khung chữ cao hơn chữ mẫu (chữ mới xuống thêm dòng, có thể tràn hoặc đè lên chữ, ảnh khác). Công cụ chỉ báo, không tự đổi cỡ chữ.
8. Mở link, kiểm tra, sửa tay những chỗ cần sửa (ví dụ các ô được báo dài hơn chữ mẫu), rồi xuất MP4 hoặc chia sẻ như bình thường.

## 4. Giới hạn cần biết

- Công cụ không thêm hay bớt slide. Thông tin không có ô để điền thì bạn tự sửa tay trong Canva.
- Chữ dài vẫn được điền nguyên văn, có thể tràn khung (ở chế độ không gắn nhãn, công cụ báo ô nào bị dài ra).
- Một số font viết tay trong template không có chữ tiếng Việt có dấu: Canva hiện phần có dấu (ví dụ "ường") bằng font khác. Công cụ không phát hiện được, hãy đổi font trong mẫu gốc.
- Ảnh tải lên Canva được thu về tối đa 3000px ở cạnh dài, đủ cho thiệp và video 4K.
- Ảnh và dữ liệu của mỗi đơn được lưu trong `~/Library/Application Support/CanvaWedding/orders/` và tự xóa sau 7 ngày. Ảnh gốc bạn chọn không bao giờ bị di chuyển hay xoá.
- Một key Gemini miễn phí dùng chung cho cả nhóm: nhiều người chạy cùng lúc sẽ phải chờ lượt. Khi việc chờ thành thường xuyên, đổi sang key trả phí trong `.env` rồi build lại, không cần sửa code.
- Canva cho phép tải lên tối đa 30 ảnh mỗi phút. Đơn có nhiều ảnh có thể mất vài phút ở bước điền.
- Canva đã thông báo sẽ áp giới hạn sử dụng Autofill trong tương lai.
- Ảnh HEIC (iPhone) được đọc bằng lệnh `sips` có sẵn của macOS; ô ảnh HEIC trong danh sách ảnh chỉ hiện tên file.

## 5. Kiểm tra kỹ thuật

```bash
cargo test --workspace
```

Lệnh này chạy các bài kiểm tra cho lịch âm, thuật toán xếp ảnh, xử lý dữ liệu các trường, đọc link Canva, chuẩn hóa phản hồi của AI, client Gemini/Canva/Drive/KV và quy trình đơn.

Thử nhanh các kết nối thật (dùng key trong `.env` của máy build):

```bash
cargo run --release -p wedding_core --example smoke -- gemini   # gọi Gemini
cargo run --release -p wedding_core --example smoke -- canva    # kiểm tra kết nối Canva
cargo run --release -p wedding_core --example smoke -- kv       # mẫu dùng chung có bật không
cargo run --release -p wedding_core --example smoke -- card ảnh-thiệp.jpg
cargo run --release -p wedding_core --example run_order -- <link template> <file nội dung> [ảnh...] [--trai] [--gai] [--fill]
```

`--trai` và `--gai` chọn thiệp cần tạo (không ghi là Bản chung). `run_order --fill` tạo design thật trong tài khoản Canva chung.
