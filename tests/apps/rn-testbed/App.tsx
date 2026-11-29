// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import React from 'react';
import { StatusBar } from 'expo-status-bar';
import { FlatList, Modal, StyleSheet, Text, TextInput, TouchableOpacity, View } from 'react-native';

export default function App() {
  const [name, setName] = React.useState('');
  const [greetingVisible, setGreetingVisible] = React.useState(false);
  const [modalVisible, setModalVisible] = React.useState(false);

  const items = Array.from({ length: 50 }, (_, i) => `Item ${i + 1}`);

  return (
    <View style={styles.container}>
      <StatusBar style="auto" />
      <TextInput
        testID="name_field"
        style={styles.input}
        placeholder="Name"
        value={name}
        onChangeText={setName}
      />
      <TouchableOpacity testID="submit_button" style={styles.button} onPress={() => setGreetingVisible(true)}>
        <Text>Submit</Text>
      </TouchableOpacity>
      {greetingVisible && <Text testID="greeting">Hello, {name}</Text>}
      <FlatList
        data={items}
        keyExtractor={(item) => item}
        renderItem={({ item }) => (
          <TouchableOpacity testID={`row_${item.split(' ')[1]}`} style={styles.row} onPress={() => {}}>
            <Text>{item}</Text>
          </TouchableOpacity>
        )}
      />
      <TouchableOpacity testID="open_modal" style={styles.button} onPress={() => setModalVisible(true)}>
        <Text>Open modal</Text>
      </TouchableOpacity>
      <Modal visible={modalVisible} transparent={false} onRequestClose={() => setModalVisible(false)}>
        <View style={styles.modal}>
          <Text>Heads up</Text>
          <TouchableOpacity testID="close_modal" style={styles.button} onPress={() => setModalVisible(false)}>
            <Text>Close</Text>
          </TouchableOpacity>
        </View>
      </Modal>
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, backgroundColor: '#fff', padding: 16 },
  input: { height: 44, borderWidth: 1, borderColor: '#ccc', marginBottom: 12 },
  button: { height: 44, backgroundColor: '#007AFF', alignItems: 'center', justifyContent: 'center', marginBottom: 8 },
  row: { height: 44, borderBottomWidth: 1, borderBottomColor: '#eee', alignItems: 'center', justifyContent: 'center' },
  modal: { flex: 1, backgroundColor: '#fff', padding: 16, alignItems: 'center', justifyContent: 'center' },
});
