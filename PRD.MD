projectname : workawatcher
target machine for agent : windows 7, windows 10, windows 11 all versions
target machine specs : POS, dengan printer LAN dan dot matrix yang semuanya terkoneksi menggunakan LAN. rata-rata typenya adalah epson TM-U220 untuk dotmatrix, epson TM-T82, epson TM-T82X, HPRT, Iware dll.
symptom : komputer sering lemot, aplikasi tertentu sering not responding, beberapa kali printer sering lambat keluar semenjak ditekan print dari aplikasi sampai terprint. tapi pembacaan task manager tidak menunjukan sesuatu yang aneh, usage processor aman, usage ram aman, ssd dan hdd healthnya bagus.
frontend (agent) :  
stack : RUST
    1. aplikasi ini akan berjalan sebagai agent yang punya fungsi untuk menganalisa kenapa symptom tersebut terjadi.
    2. agent akan terminimize ke tray icon dipojok kanan bawah saat berjalan.
    3. ketika didouble klik agent akan menampilkan sebuah ui kecil untuk status pekerjaan, status pengiriman data ke dashboard watcher, beberapa field konfigurasi yang bisa dirubah kapan saja, tombol stop dan start agent
    4. agent akan terinstall di path D:\KS\watcher\
    5. semua proses analisa akan dijalankan dibackground
    6. seluruh hasil analisa akan dikirim ke dashboard watcher. beserta dengan summary dan langkah perbaikan yang bisa direkomendasikan dan dilakukan.
    7. agent akan bekerja terus selama komputer menyala sampai benar benar menemukan root causenya. tapi tidak boleh membebani resource. 
    8. agent bisa membaca alur data yang sedang berjalan, resource yang dipakai setiap aplikasi, peak usage dan peak time setiap aplikasi, menganalisa kenapa bisa sebuah aplikasi spesifik dimesin itu tiba tiba usagenya melonjak.
    9. intinya agent ini harus mencari anomali dari segala sisi, segala aspek, bahkan bisa sampai dilevel windows, kenapa symptomnya bisa terjadi.
    10. agent akan mengirim data setiap 30 menit sekali ke watcher, waktu yang precise, dimulai dari jam 09.00 sampai jam 22.00. jika ada perbedaan zona waktu antara machine agent dan dashboard abaikan saja. pengiriman data dilakukan sesuai jam client
backend (dashboard) :
stack : PHP atau TYPESCRIPT
    1. dashboard akan menampilkan data yang dikirim dari agent. 
    2. satu waktu akan ada banyak agent yang mengirim data.
    3. seluruh data akan disimpan ke database sqlite maksimal 14 hari.
    4. saya tidak mau ada konfigurasi yang ribet antara dashboard dan agent.
    5. ketika dashboard menerima sebuah input dari agent yang benar benar baru pertama kali mengirim data. dashboard akan otomatis menerima dan menampilkannya langsung. lalu saya bisa memberikan nama site atau identitas agar saya bisa tahu ini client yang mana.
    6. dashboard bisa dideploy ke docker, podman, lxc dengan port yang terexpose bisa custom ataupun baremetal.
work rules : 
    1. buat versioning untuk setiap perubahan baik untuk agent dan dashboard.
    2. versi agent dan dashboard bisa berbeda tergantung update dari masing masing.
    3. semua release pertama dimulai dari versi 0.1.0 
    4. setiap update langsung commit