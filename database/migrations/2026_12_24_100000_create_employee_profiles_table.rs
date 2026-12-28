use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_profiles", |table| {
            table.id();
            table
                .big_integer("employee_id")
                .unique()
                .comment("users.id pemilik profil (1:1)");
            table.string("full_name").comment("Nama lengkap di formulir");
            table.string("gender").comment("male / female");
            table.string("nip").comment("Nomor induk pegawai");
            table.string("birth_place").comment("Tempat lahir");
            table.date("birth_date").comment("Tanggal lahir");
            table.text("address").comment("Alamat rumah");
            table.string("phone").comment("Telepon pribadi");
            table.string("office_phone").nullable().comment("Telepon kantor");
            table.string("office_email").comment("Email kantor (penanda tangan Documenso)");
            table.string("department_code").comment("Kode departemen");
            table.string("position_code").comment("Kode jabatan");
            table.timestamps();
        })
        .await
}
