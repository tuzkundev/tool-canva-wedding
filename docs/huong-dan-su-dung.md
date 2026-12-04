# Hướng dẫn sử dụng công cụ điền thiệp cưới Canva

Công cụ này là một trang web chạy trên máy Mac của bạn. Mỗi đơn, bạn dán link template Canva đã gắn nhãn, dán nội dung khách gửi và kéo thả ảnh. Công cụ dùng Gemini để đọc nội dung và phân loại ảnh, tự tính ngày âm lịch, rồi tạo một hoặc hai design mới trong Canva. Template gốc không bao giờ bị sửa. Việc xuất MP4 và chia sẻ link bạn tự làm trong Canva như bình thường.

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
5. Để trống `GOOGLE_DRIVE_API_KEY` trong `.env`. Công cụ sẽ dùng luôn `GEMINI_API_KEY`.

**Cách 2: tạo key riêng chỉ cho Drive (khuyên dùng)**

1. Làm bước 2 và 3 ở trên để bật Google Drive API. Có thể dùng project bất kỳ.
2. Vào **APIs & Services > Credentials**, bấm **Create credentials > API key**.
3. Bấm vào key vừa tạo. Ở **API restrictions**, chọn **Restrict key** và chỉ tích **Google Drive API**, rồi bấm **Save**.
4. Copy key, dán vào dòng `GOOGLE_DRIVE_API_KEY=` trong file `.env`. Không gửi key cho người khác.

**Kiểm tra:** khởi động lại công cụ (`Ctrl+C` rồi `npm start`), dán link form hoặc link thư mục Drive của một đơn vào ô nội dung, không chọn ảnh, rồi bấm **Đọc nội dung & chọn ảnh**. Thành công thì phần xem lại hiện "Đã tự tải N ảnh từ link Google Drive". Các lỗi thường gặp:

| Thông báo | Cách sửa |
|---|---|
| "Drive API has not been used in project…" hoặc "…is disabled" | Chưa bật Google Drive API, hoặc bật nhầm project. Làm lại bước 2 và 3. Sau khi bật, đợi vài phút rồi thử lại. |
| "Requests to this API … are blocked" | Key bị giới hạn API. Làm bước 4 của cách 1. |
| "Không tìm thấy thư mục/ảnh trên Google Drive…" | Thư mục của khách chưa chia sẻ công khai. Nhờ khách đổi quyền chia sẻ thành "Bất kỳ ai có đường liên kết", hoặc tự tải ảnh về rồi kéo thả. |

Link Google Photos không tải tự động được, vì Google Photos không dùng Drive API.

### 1.3. Cài công cụ

Máy cần có Node.js phiên bản 24 trở lên.

```bash
cd /Users/quannguyen/Devs/tool-canva-wedding
npm install
cp .env.example .env
```

Mở file `.env` và điền `CANVA_CLIENT_ID`, `CANVA_CLIENT_SECRET`, `GEMINI_API_KEY`. File này chỉ nằm trên máy bạn và không được đưa lên git.

### 1.4. Chạy và kết nối Canva

```bash
npm start
```

Mở trình duyệt tại `http://127.0.0.1:3210`. Bấm **Kết nối Canva**, rồi bấm **Allow** trên trang của Canva. Bạn chỉ cần làm việc này một lần, sau đó công cụ tự giữ kết nối.

Lưu ý: phải mở bằng địa chỉ `127.0.0.1`, không dùng `localhost`, vì Canva chỉ chấp nhận đúng Redirect URL đã khai báo.

## 2. Hai cách dùng template

Công cụ tự chọn cách theo từng template: template có nhãn Data field thì dùng **cách gắn nhãn** (mục 2a), template chưa có nhãn nào thì dùng **chế độ không gắn nhãn** (mục 2b). Bấm **Kiểm tra nhãn** để biết template đang dùng cách nào.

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

Với mẫu dùng lại nhiều, hãy duyệt "bản đồ ô chữ" một lần ở trang **Quản lý mẫu** (link trên thanh trên cùng, hoặc `/templates.html`). Sau đó mọi đơn dùng mẫu này điền đúng ô, đúng kiểu chữ, và cùng một nội dung luôn cho ra cùng một chữ.

1. Dán link mẫu, bấm **AI đề xuất** (khoảng 15–60 giây). Mỗi ô chữ nhận một cách xử lý:
   - **Điền theo khuôn:** ô có tên, ngày, giờ, địa điểm. Khuôn là chữ mẫu với các chỗ trống, ví dụ `Đám cưới của \n{bride_name|last2} & {groom_name|last2}` hay `{ceremony_solar_date|weekday}, {ceremony_solar_date|DD.MM.YYYY}`. Dùng ô **+ Chèn trường…** để thêm chỗ trống. Bộ lọc: `last1`/`last2` (tên gọi 1 hoặc 2 chữ), `upper`, `lower`, `title`, `weekday` (thứ), `lunar`, `lunar_dm`, `lunar_day`, `lunar_month`, `lunar_year` (ngày âm do code tính), hoặc định dạng ngày viết bằng `D DD M MM YY YYYY`. `{ceremony_name}` tự thành "Lễ Vu Quy" ở bản nhà gái và "Lễ Thành Hôn" ở bản còn lại.
   - **Giữ nguyên:** tiêu đề, câu trang trí.
   - **AI viết lại mỗi đơn:** đoạn văn dài có lồng thông tin riêng (lời mời, câu chuyện).
   - **Sửa tay mỗi đơn:** thông tin khách thường không gửi (email, số điện thoại).
2. Kiểm tra từng ô "Điền theo khuôn". Công cụ dựng lại chữ mẫu từ khuôn bằng thông tin của cặp mẫu: **✓** là khớp; **△/✗** là khuôn có thể sai (nhầm cô dâu với chú rể, sai định dạng ngày) hoặc phần chữ cố định đang không dấu. Dòng "Ví dụ" cho thấy ô đó trông thế nào với một cặp đôi tên dài. AI thường nhầm vài ô; công cụ tự sửa những ô mà nó chứng minh được là đúng (khuôn mới dựng lại đúng chữ mẫu).
3. Bấm **Duyệt bản đồ**. Bản đồ lưu ở `.data/templates/<mã mẫu>.json`.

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

Sau khi gắn nhãn xong, dán link template vào công cụ và bấm **Kiểm tra nhãn** để xem công cụ đọc được những ô nào và có ô nào sai quy ước không.

## 3. Làm một đơn

1. Dán link template (link trên thanh địa chỉ khi mở design trong Canva).
2. Dán nội dung khách gửi. Có ba cách:
   - **Khách điền form Google Sheet:** dán link sheet. Công cụ tự tải form về và đọc theo từng cột: cột Nhà trai cho bản nhà trai, cột Nhà gái cho bản nhà gái. Thông tin chỉ ghi ở một cột nhưng là của chung (tên cô dâu, chú rể) thì dùng cho cả hai bản. Sheet phải bật chia sẻ "Bất kỳ ai có đường liên kết đều có thể xem". Có thể viết thêm ghi chú bên dưới link.
   - **Không có form:** dán tin nhắn Zalo/Messenger như bình thường.
   - **Khách gửi ảnh thiệp giấy:** trong ô **Khách gửi ảnh thiệp giấy?**, bấm **Đọc ảnh thiệp** hoặc kéo thả ảnh vào khung đó. Có thể chọn nhiều ảnh của cùng một thiệp (mặt trước, mặt sau), tối đa 6 ảnh. Sau khoảng 10–30 giây, AI liệt kê từng thông tin đọc được (tên cô dâu, chú rể, bố mẹ, ngày, giờ, địa điểm). Bỏ tích những mục không muốn dùng, rồi bấm **Thêm N mục vào nội dung**. Các mục được chép vào ô nội dung dưới dòng "Thông tin từ thiệp giấy:", nên bạn sửa chữ đọc sai ngay trong ô đó, hoặc dùng chung với link form và tin nhắn. Ảnh thiệp chỉ dùng để đọc chữ, không được lưu lại và không đưa vào kho ảnh của thiệp.
3. Ảnh khách gửi:
   - Nếu nội dung (tin nhắn hoặc form) có link thư mục Google Drive, bạn không cần chọn ảnh. Công cụ tự tải tối đa 100 ảnh từ link.
   - Nếu không có link, hoặc link không tải được, hãy kéo thả ảnh vào. Gửi dư cũng được.
   - Nếu bạn đã chọn ảnh, công cụ chỉ dùng ảnh bạn chọn và bỏ qua link.
4. Chọn **1 bản** hoặc **2 bản (nhà gái + nhà trai)**.
5. Bấm **Đọc nội dung & chọn ảnh**, rồi đợi khoảng 30–90 giây.
6. Xem lại kết quả. Ở đầu phần xem lại, công cụ có thể hiện hai loại nhắc nhở:
   - **Cần kiểm tra lại với khách:** khi ngày âm khách tự ghi, ví dụ "18/12/2026 (11/11 Bính Ngọ)", không khớp với lịch âm Việt Nam. Thiệp luôn dùng ngày âm do công cụ tính, nhưng bạn nên hỏi lại khách xem ngày dương có đúng không.
   - **Nguồn ảnh:** báo số ảnh đã tự tải từ Google Drive. Nếu chưa có ảnh nào (không có link, hoặc link Google Photos), công cụ nhắc bạn kéo thả ảnh vào rồi bấm đọc lại.

   Sau đó kiểm tra các phần sau:
   - Sửa trực tiếp các ô chữ. Ô tô màu vàng là ô chưa có dữ liệu.
   - Ảnh đã được xếp theo theme: ảnh cùng bộ nằm chung một slide, hết bộ này mới sang bộ khác, ảnh dư của một bộ chuyển sang slide sau. Nếu có nhiều ảnh hơn số ô, công cụ chia số ô cho các bộ theo tỉ lệ số ảnh của từng bộ (bộ nhiều ảnh được nhiều ô hơn), và trong mỗi bộ giữ những ảnh đẹp nhất. Nhờ vậy thiệp có đủ các bộ trang phục.
   - Muốn đổi ảnh: bấm vào ô ảnh, rồi bấm ảnh muốn đặt vào trong kho ảnh.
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
- Ảnh và dữ liệu của mỗi đơn được lưu trong thư mục `.data/orders/` và tự xóa sau 7 ngày.
- Canva cho phép tải lên tối đa 30 ảnh mỗi phút. Đơn có nhiều ảnh có thể mất vài phút ở bước điền.
- Canva đã thông báo sẽ áp giới hạn sử dụng Autofill trong tương lai.
- Đổi cổng chạy (`PORT` trong `.env`) thì phải sửa Redirect URL trong Developer Portal cho khớp.

## 5. Kiểm tra kỹ thuật

```bash
npm test
```

Lệnh này chạy các bài kiểm tra cho lịch âm, thuật toán xếp ảnh, xử lý dữ liệu các trường, đọc link Canva và chuẩn hóa phản hồi của AI.
